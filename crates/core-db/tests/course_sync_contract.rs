use std::fs;
use std::path::Path;
use std::sync::Arc;

use american_grove_core::db::backup::{export_snapshot, restore_snapshot};
use american_grove_core::db::course_sync::{
    add_files_to_level, configure_auto_sync, create_series_in_library, link_course_folder,
    rename_course_asset, resolve_sync_conflict, set_level_cover, set_series_cover, sync_course,
    sync_due_courses, update_level_details, AddFilesToLevelInput, ConfigureAutoSyncInput,
    ResolveConflictInput, UpdateLevelDetailsInput,
};
use american_grove_core::db::courses::{
    course_tree, create_level, get_lesson_detail, search_course_text, CreateLevelInput,
    CreateSeriesInput,
};
use american_grove_core::db::level_folders::{
    add_files_to_level_folder, bind_level_folder, configure_level_auto_sync, create_level_folder,
    level_folder_tree, rename_level_folder, resolve_level_conflict, sync_due_level_folders,
    sync_level_folder,
};
use american_grove_core::db::{open_database, open_memory_database};
use american_grove_core::error::ErrorCode;
use american_grove_core::ingest::little_fox_importer::{import_source, ImportSourceInput};
use american_grove_core::secrets::MemorySecretStore;
use american_grove_core::AppState;

async fn state() -> AppState {
    AppState::new(
        open_memory_database().await.unwrap(),
        "test",
        Arc::new(MemorySecretStore::default()),
    )
}
fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}
fn srt(line: &str) -> Vec<u8> {
    format!("1\n00:00:00,000 --> 00:00:02,000\n{line}\n").into_bytes()
}

#[tokio::test]
async fn manual_course_uploads_covers_rename_and_backup_round_trip() {
    let temp = tempfile::tempdir().unwrap();
    let state = AppState::new(
        open_database(&temp.path().join("state.sqlite3"))
            .await
            .unwrap(),
        "test",
        Arc::new(MemorySecretStore::default()),
    );
    let library = temp.path().join("library");
    let app_data = temp.path().join("app-data");
    fs::create_dir_all(&app_data).unwrap();
    let sid = create_series_in_library(
        &state,
        CreateSeriesInput {
            title: "My Course".into(),
            description: Some("Speaking".into()),
            source_type: None,
        },
        &library,
    )
    .await
    .unwrap();
    let lid = create_level(
        &state,
        CreateLevelInput {
            series_id: sid,
            level_code: "L1".into(),
            title: "Starter".into(),
            sort_order: None,
        },
    )
    .await
    .unwrap();
    update_level_details(
        &state,
        UpdateLevelDetailsInput {
            id: lid,
            title: "Daily Talk".into(),
            description: Some("Warmups".into()),
        },
    )
    .await
    .unwrap();
    let image = temp.path().join("cover.png");
    write(&image, b"\x89PNG\r\n\x1a\npublic-test-cover");
    let sc = set_series_cover(&state, sid, image.to_str(), &app_data)
        .await
        .unwrap()
        .unwrap();
    let lc = set_level_cover(&state, lid, image.to_str(), &app_data)
        .await
        .unwrap()
        .unwrap();
    assert!(Path::new(&sc).is_file() && Path::new(&lc).is_file());

    let uploads = temp.path().join("uploads");
    let files = [
        ("ep01.mp4", b"video".to_vec()),
        ("ep01.srt", srt("Take your time.")),
        ("ep01.zh.srt", srt("慢慢来。")),
        ("ep02.m4a", b"audio".to_vec()),
        ("ep02.txt", b"Catch up later.".to_vec()),
    ];
    let paths: Vec<String> = files
        .iter()
        .map(|(name, bytes)| {
            let p = uploads.join(name);
            write(&p, bytes);
            p.to_string_lossy().to_string()
        })
        .collect();
    let out = add_files_to_level(
        &state,
        AddFilesToLevelInput {
            level_id: lid,
            file_paths: paths,
        },
        &library,
    )
    .await
    .unwrap();
    assert_eq!(
        (
            out.files_added,
            out.lessons_created.len(),
            out.sync_recommended
        ),
        (5, 2, false)
    );
    let tree = course_tree(&state).await.unwrap();
    let course = tree.iter().find(|s| s.id == sid).unwrap();
    assert_eq!(course.cover_path.as_deref(), Some(sc.as_str()));
    assert_eq!(course.description.as_deref(), Some("Speaking"));
    assert!(course.managed_root.is_some());
    let level = &course.levels[0];
    assert_eq!(
        (
            level.title.as_str(),
            level.description.as_deref(),
            level.cover_path.as_deref()
        ),
        ("Daily Talk", Some("Warmups"), Some(lc.as_str()))
    );
    let ep01 = level.lessons.iter().find(|l| l.title == "ep01").unwrap();
    assert_eq!(ep01.files.len(), 3);
    let asset_id = ep01
        .files
        .iter()
        .find(|f| f.file_name == "ep01.srt")
        .unwrap()
        .id;
    let renamed = rename_course_asset(&state, asset_id, "warm-greeting.srt", &library)
        .await
        .unwrap();
    assert!(!renamed.written_to_source);
    let course = &course_tree(&state).await.unwrap()[0];
    let renamed_file = course.levels[0]
        .lessons
        .iter()
        .flat_map(|l| &l.files)
        .find(|f| f.id == asset_id)
        .unwrap();
    assert_eq!(renamed_file.file_name, "warm-greeting.srt");
    assert!(get_lesson_detail(&state, ep01.id)
        .await
        .unwrap()
        .assets
        .iter()
        .find(|a| a.id == asset_id)
        .unwrap()
        .file_path
        .ends_with("warm-greeting.srt"));

    let backup = temp.path().join("sync-backup.sqlite3");
    export_snapshot(&state, backup.to_str().unwrap())
        .await
        .unwrap();
    sqlx::query("DELETE FROM series")
        .execute(&state.pool)
        .await
        .unwrap();
    assert_eq!(
        restore_snapshot(&state, backup.to_str().unwrap())
            .await
            .unwrap()
            .tables_restored,
        19
    );
    let restored = course_tree(&state).await.unwrap();
    assert_eq!(
        restored[0].levels[0].description.as_deref(),
        Some("Warmups")
    );
    assert_eq!(
        restored[0].levels[0]
            .lessons
            .iter()
            .map(|l| l.files.len())
            .sum::<usize>(),
        5
    );
}

#[tokio::test]
async fn imported_folder_sync_add_modify_delete_rename_and_push_rename_back() {
    let state = state().await;
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("External Course");
    let ep01 = source.join("Level 1/Episode 01");
    write(&ep01.join("video.mp4"), b"original video");
    write(&ep01.join("captions.srt"), &srt("Original caption."));
    write(&ep01.join("extra.srt"), &srt("Delete me externally."));
    let library = temp.path().join("library");
    let imported = import_source(
        &state,
        ImportSourceInput {
            source_path: source.to_string_lossy().to_string(),
            title: None,
        },
        &library,
    )
    .await
    .unwrap();
    let sid = imported.series[0].series_id;
    let tree = course_tree(&state).await.unwrap();
    let course = tree.iter().find(|s| s.id == sid).unwrap();
    let canonical_source = fs::canonicalize(&source).unwrap();
    assert_eq!(
        course.sync_root.as_deref(),
        Some(canonical_source.to_string_lossy().as_ref())
    );
    let managed = Path::new(course.managed_root.as_deref().unwrap()).to_path_buf();
    let lid = course.levels[0].id;
    let video_id = course.levels[0].lessons[0]
        .files
        .iter()
        .find(|f| f.file_name == "video.mp4")
        .unwrap()
        .id;
    let initial = sync_course(&state, sid).await.unwrap();
    assert_eq!((initial.added, initial.conflicts.len()), (0, 0));

    let ep02 = source.join("Level 1/Episode 02");
    write(&ep02.join("audio.m4a"), b"new audio");
    write(&ep02.join("episode.srt"), &srt("Welcome to episode two."));
    let added = sync_course(&state, sid).await.unwrap();
    assert_eq!(added.added, 2);
    assert!(managed.join("Level 1/Episode 02/audio.m4a").is_file());
    assert_eq!(
        course_tree(&state).await.unwrap()[0].levels[0]
            .lessons
            .len(),
        2
    );

    write(&ep01.join("captions.srt"), &srt("Pulled caption update."));
    let pulled = sync_course(&state, sid).await.unwrap();
    assert_eq!((pulled.updated, pulled.pulled), (1, 1));
    assert_eq!(
        search_course_text(&state, "pulled caption", 5)
            .await
            .unwrap()
            .len(),
        1
    );
    fs::rename(ep02.join("audio.m4a"), ep02.join("audio-renamed.m4a")).unwrap();
    let renamed = sync_course(&state, sid).await.unwrap();
    assert_eq!(renamed.renamed, 1);
    assert!(managed
        .join("Level 1/Episode 02/audio-renamed.m4a")
        .is_file());
    assert!(!managed.join("Level 1/Episode 02/audio.m4a").exists());
    fs::remove_file(ep01.join("extra.srt")).unwrap();
    let deleted = sync_course(&state, sid).await.unwrap();
    assert_eq!(deleted.deleted, 1);
    assert!(!managed.join("Level 1/Episode 01/extra.srt").exists());

    let upload = temp.path().join("app-note.txt");
    write(&upload, b"Uploaded in software.");
    let batch = add_files_to_level(
        &state,
        AddFilesToLevelInput {
            level_id: lid,
            file_paths: vec![upload.to_string_lossy().to_string()],
        },
        &library,
    )
    .await
    .unwrap();
    assert!(batch.sync_recommended);
    let pushed = sync_course(&state, sid).await.unwrap();
    assert!(pushed.pushed >= 1);
    let course = &course_tree(&state).await.unwrap()[0];
    let uploaded_rel = course.levels[0]
        .lessons
        .iter()
        .flat_map(|l| &l.files)
        .find(|f| f.file_name == "app-note.txt")
        .unwrap()
        .relative_path
        .clone()
        .unwrap();
    assert!(source.join(uploaded_rel).is_file());
    let app_renamed = rename_course_asset(&state, video_id, "renamed-video.mp4", &library)
        .await
        .unwrap();
    assert!(app_renamed.written_to_source);
    assert!(source
        .join("Level 1/Episode 01/renamed-video.mp4")
        .is_file());
    assert!(!source.join("Level 1/Episode 01/video.mp4").exists());
    assert!(managed
        .join("Level 1/Episode 01/renamed-video.mp4")
        .is_file());
}

#[tokio::test]
async fn conflicts_keep_both_versions_and_resolve_in_each_direction() {
    let state = state().await;
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("Conflict Course");
    let rel = "Level 1/Episode 01/notes.srt";
    write(&source.join(rel), &srt("Base text."));
    let library = temp.path().join("library");
    let imported = import_source(
        &state,
        ImportSourceInput {
            source_path: source.to_string_lossy().to_string(),
            title: None,
        },
        &library,
    )
    .await
    .unwrap();
    let sid = imported.series[0].series_id;
    let tree = course_tree(&state).await.unwrap();
    let managed = Path::new(tree[0].managed_root.as_deref().unwrap()).join(rel);
    let external = source.join(rel);

    write(&external, &srt("External version."));
    write(&managed, &srt("Managed version."));
    let c = sync_course(&state, sid).await.unwrap();
    assert_eq!((c.status.as_str(), c.conflicts.len()), ("conflicts", 1));
    assert!(fs::read_to_string(&external)
        .unwrap()
        .contains("External version"));
    assert!(fs::read_to_string(&managed)
        .unwrap()
        .contains("Managed version"));
    let left = resolve_sync_conflict(
        &state,
        ResolveConflictInput {
            conflict_id: c.conflicts[0].id,
            choice: "external".into(),
        },
    )
    .await
    .unwrap();
    assert!(left.is_empty());
    assert!(fs::read_to_string(&managed)
        .unwrap()
        .contains("External version"));
    assert_eq!(
        search_course_text(&state, "external version", 5)
            .await
            .unwrap()
            .len(),
        1
    );

    write(&external, &srt("External second."));
    write(&managed, &srt("Managed winner."));
    let c = sync_course(&state, sid).await.unwrap();
    let left = resolve_sync_conflict(
        &state,
        ResolveConflictInput {
            conflict_id: c.conflicts[0].id,
            choice: "managed".into(),
        },
    )
    .await
    .unwrap();
    assert!(left.is_empty());
    assert!(fs::read_to_string(&external)
        .unwrap()
        .contains("Managed winner"));
    assert_eq!(
        search_course_text(&state, "managed winner", 5)
            .await
            .unwrap()
            .len(),
        1
    );

    fs::remove_file(&external).unwrap();
    write(&managed, &srt("Managed changed after delete."));
    let c = sync_course(&state, sid).await.unwrap();
    assert_eq!(c.conflicts[0].kind, "external_deleted_managed_modified");
    resolve_sync_conflict(
        &state,
        ResolveConflictInput {
            conflict_id: c.conflicts[0].id,
            choice: "managed".into(),
        },
    )
    .await
    .unwrap();
    assert!(fs::read_to_string(&external)
        .unwrap()
        .contains("Managed changed"));
}

#[tokio::test]
async fn auto_sync_obeys_interval_and_disable_switch() {
    let state = state().await;
    let temp = tempfile::tempdir().unwrap();
    let library = temp.path().join("library");
    let sid = create_series_in_library(
        &state,
        CreateSeriesInput {
            title: "Auto".into(),
            description: None,
            source_type: None,
        },
        &library,
    )
    .await
    .unwrap();
    let lid = create_level(
        &state,
        CreateLevelInput {
            series_id: sid,
            level_code: "L1".into(),
            title: "Level 1".into(),
            sort_order: None,
        },
    )
    .await
    .unwrap();
    let source = temp.path().join("linked");
    fs::create_dir_all(&source).unwrap();
    link_course_folder(&state, sid, source.to_str().unwrap(), &library)
        .await
        .unwrap();
    assert_eq!(
        configure_auto_sync(
            &state,
            ConfigureAutoSyncInput {
                series_id: sid,
                auto_sync_enabled: true,
                sync_interval_sec: 5
            }
        )
        .await
        .unwrap_err()
        .code,
        ErrorCode::ErrInvalidInput
    );
    configure_auto_sync(
        &state,
        ConfigureAutoSyncInput {
            series_id: sid,
            auto_sync_enabled: true,
            sync_interval_sec: 60,
        },
    )
    .await
    .unwrap();
    let upload = temp.path().join("note.txt");
    write(&upload, b"First note.");
    add_files_to_level(
        &state,
        AddFilesToLevelInput {
            level_id: lid,
            file_paths: vec![upload.to_string_lossy().to_string()],
        },
        &library,
    )
    .await
    .unwrap();
    assert!(sync_due_courses(&state)
        .await
        .unwrap()
        .iter()
        .any(|r| r.series_id == sid && r.pushed >= 1));
    assert!(!sync_due_courses(&state)
        .await
        .unwrap()
        .iter()
        .any(|r| r.series_id == sid));
    sqlx::query(
        "UPDATE course_sync_settings SET last_sync_at = last_sync_at - 61 WHERE series_id = ?1",
    )
    .bind(sid)
    .execute(&state.pool)
    .await
    .unwrap();
    write(&source.join("L1/evening.txt"), b"Evening note.");
    assert!(sync_due_courses(&state)
        .await
        .unwrap()
        .iter()
        .any(|r| r.series_id == sid && r.added >= 1));
    configure_auto_sync(
        &state,
        ConfigureAutoSyncInput {
            series_id: sid,
            auto_sync_enabled: false,
            sync_interval_sec: 60,
        },
    )
    .await
    .unwrap();
    sqlx::query("UPDATE course_sync_settings SET last_sync_at = 0 WHERE series_id = ?1")
        .bind(sid)
        .execute(&state.pool)
        .await
        .unwrap();
    assert!(!sync_due_courses(&state)
        .await
        .unwrap()
        .iter()
        .any(|r| r.series_id == sid));
}

#[tokio::test]
async fn level_binds_deep_local_tree_and_syncs_nested_folders_files_conflicts_uploads() {
    let state = state().await;
    let temp = tempfile::tempdir().unwrap();
    let library = temp.path().join("library");
    let sid = create_series_in_library(
        &state,
        CreateSeriesInput {
            title: "Tree Course".into(),
            description: None,
            source_type: None,
        },
        &library,
    )
    .await
    .unwrap();
    let lid = create_level(
        &state,
        CreateLevelInput {
            series_id: sid,
            level_code: "L1".into(),
            title: "Level 1".into(),
            sort_order: None,
        },
    )
    .await
    .unwrap();
    let external = temp.path().join("Level Folder");
    write(
        &external.join("Course A/Audio/intro.txt"),
        b"First listening note.",
    );
    write(
        &external.join("Course A/Video/clip.txt"),
        b"Video description.",
    );
    write(&external.join("Course B/Text/notes.txt"), b"Base notes.");
    fs::create_dir_all(external.join("Empty/Nested")).unwrap();
    let linked = bind_level_folder(&state, lid, external.to_str().unwrap(), &library)
        .await
        .unwrap();
    let managed = Path::new(&linked.managed_root).to_path_buf();
    let synced = sync_level_folder(&state, lid).await.unwrap();
    assert_eq!(synced.added, 3);
    assert!(managed.join("Course A/Audio/intro.txt").is_file());
    assert!(managed.join("Empty/Nested").is_dir());
    let tree = level_folder_tree(&state, lid).await.unwrap().unwrap();
    assert_eq!(tree.directories.len(), 3);
    let course_a = tree
        .directories
        .iter()
        .find(|d| d.name == "Course A")
        .unwrap();
    assert!(course_a
        .directories
        .iter()
        .any(|d| d.name == "Audio" && d.files.iter().any(|f| f.file_name == "intro.txt")));
    let course_view = course_tree(&state).await.unwrap();
    let level = &course_view[0].levels[0];
    assert!(level
        .folder_tree
        .as_ref()
        .unwrap()
        .directories
        .iter()
        .any(|d| d.name == "Course B"));
    assert!(level.external_root.is_some());

    write(
        &external.join("Course A/Audio/intro.txt"),
        b"Updated listening note from disk.",
    );
    let pulled = sync_level_folder(&state, lid).await.unwrap();
    assert_eq!(pulled.updated, 1);
    assert!(fs::read_to_string(managed.join("Course A/Audio/intro.txt"))
        .unwrap()
        .contains("Updated listening note"));
    assert_eq!(
        search_course_text(&state, "updated listening", 5)
            .await
            .unwrap()
            .len(),
        1
    );

    write(
        &external.join("Course B/Text/notes.txt"),
        b"External notes version.",
    );
    write(
        &managed.join("Course B/Text/notes.txt"),
        b"Managed notes version.",
    );
    let conflict = sync_level_folder(&state, lid).await.unwrap();
    assert_eq!(conflict.conflicts.len(), 1);
    let left = resolve_level_conflict(&state, conflict.conflicts[0].id, "external")
        .await
        .unwrap();
    assert!(left.is_empty());
    assert!(fs::read_to_string(managed.join("Course B/Text/notes.txt"))
        .unwrap()
        .contains("External notes version"));

    let created = create_level_folder(&state, lid, "Course A", "Grammar")
        .await
        .unwrap();
    assert_eq!(created, "Course A/Grammar");
    assert!(managed.join(&created).is_dir() && external.join(&created).is_dir());
    let renamed = rename_level_folder(&state, lid, &created, "Grammar Notes")
        .await
        .unwrap();
    assert_eq!(renamed, "Course A/Grammar Notes");
    assert!(managed.join(&renamed).is_dir() && external.join(&renamed).is_dir());
    let upload = temp.path().join("uploaded-words.txt");
    write(&upload, b"Words uploaded into a selected folder.");
    let batch = add_files_to_level_folder(
        &state,
        lid,
        &renamed,
        &[upload.to_string_lossy().to_string()],
    )
    .await
    .unwrap();
    assert_eq!(batch.files_added, 1);
    let pushed = sync_level_folder(&state, lid).await.unwrap();
    assert!(pushed.pushed >= 1);
    assert!(external
        .join("Course A/Grammar Notes/uploaded-words.txt")
        .is_file());

    configure_level_auto_sync(&state, lid, true, 60)
        .await
        .unwrap();
    sqlx::query("UPDATE level_folder_bindings SET last_sync_at = 0 WHERE level_id = ?1")
        .bind(lid)
        .execute(&state.pool)
        .await
        .unwrap();
    write(
        &external.join("Course B/Text/auto.txt"),
        b"Automatically discovered.",
    );
    let due = sync_due_level_folders(&state).await.unwrap();
    assert!(due.iter().any(|r| r.level_id == lid && r.added >= 1));
    assert!(managed.join("Course B/Text/auto.txt").is_file());
}
