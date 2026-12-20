# Changelog

All notable changes to American Grove are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and releases use [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Level-level binding to a local folder, independent from the legacy course-root mirror.
- Arbitrary-depth directory tree mirroring with real folder hierarchy and empty-folder preservation.
- Recursive file display inside every bound Level, plus opening mapped lessons and renaming files back to both copies.
- Create and rename nested folders in the software mirror and local folder at the same time.
- Batch upload into any selected nested folder, with automatic push to the associated local directory.
- Level-level manual and automatic sync, persistent conflict queue, per-file external/software resolution, and background notifications.
- Migration `0004_level_folders`, backup/restore support and contract coverage for multi-level folder synchronisation.

## [0.2.0] - 2026-12-20

### Added

- Manual course and level creation with optional descriptions and cover images.
- Batch upload of audio, video, subtitle, PDF, DOCX and text assets under a level, with automatic lesson grouping.
- Application-managed course mirrors under the local library directory.
- Manual folder synchronisation and per-course automatic synchronisation intervals from 5 minutes to 1 day.
- Three-way sync using SHA-256 baselines for external additions, edits, deletions and renames.
- Persistent conflict queue that preserves both versions and lets the user choose the external folder or software copy.
- Real file names under each lesson, in-app rename, collision checks and write-back to the linked computer folder.
- Level profiles and cover storage in `library/covers`.
- Background sync monitor with macOS notifications for unresolved conflicts.
- Course-sync contract tests and backup/restore support for sync settings, profiles, asset metadata and conflicts.

### Changed

- Folder imports now remember their external source root and establish a synchronised relationship automatically.
- Legacy course assets are migrated into a canonical managed directory tree on first launch.
- Workspace release artifacts are versioned as `0.2.0`.

### Security

- Publishing continues to remap local build paths and scan both tracked text and final Universal binaries.

### Fixed

- Existing user databases without the original onboarding lessons no longer fail during startup demo seeding.

## [0.1.0] - 2026-12-20

### Added

- Initial public macOS Universal release with Tauri v2, Rust, SQLite WAL and React.
- Graded course import, AB shadowing player, AI vocabulary cards with strict JSON schema, SM-2 reviews and focus forest.
- Loopback HTTP MCP server, standalone stdio MCP executable and five Agent tools.
- macOS Keychain secret storage, SQLite backup/restore, tray badge and due notifications.

[Unreleased]: https://github.com/mozinew/american-grove/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/mozinew/american-grove/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/mozinew/american-grove/releases/tag/v0.1.0
