import { useId } from "react";
import { speciesStyle } from "../lib/api";

function Foliage({ id, scale = 1 }: { id: string; scale?: number }) {
  const s = speciesStyle[id] ?? speciesStyle.oak;
  if (id === "sakura") {
    return (
      <g>
        <path d="M120 190 C116 154 121 125 119 86 M119 143 C99 128 88 112 77 95 M120 132 C141 117 151 102 163 88 M120 112 C105 99 100 86 96 72" fill="none" stroke="#754c3b" strokeWidth="10" strokeLinecap="round" />
        {[[76, 94, 38], [105, 68, 43], [142, 76, 44], [166, 103, 34], [120, 110, 38], [62, 124, 25], [176, 128, 23]].map(([cx, cy, r], i) => <circle key={i} cx={cx} cy={cy} r={r} fill={i % 3 === 0 ? "#f8c8cf" : i % 3 === 1 ? "#ee9ca8" : "#f4aeb7"} opacity={.96} />)}
        {[[87, 81], [126, 55], [147, 91], [104, 109], [163, 112], [67, 100]].map(([x, y], i) => <circle key={i} cx={x} cy={y} r="4" fill="#fff4f0" opacity=".8" />)}
      </g>
    );
  }
  if (id === "birch") {
    return (
      <g>
        <path d="M120 194 C116 151 123 112 117 55" fill="none" stroke="#e8e8d9" strokeWidth="13" strokeLinecap="round" />
        <path d="M117 138 C100 119 88 99 78 78 M118 118 C139 99 151 81 160 59 M120 178 C135 157 146 148 157 137" fill="none" stroke="#dedecb" strokeWidth="6" strokeLinecap="round" />
        {[[91, 144, 5], [118, 113, 4], [109, 82, 4], [127, 168, 5], [101, 171, 3]].map(([x, y, r], i) => <ellipse key={i} cx={x} cy={y} rx={r + 2} ry={r - 1} fill="#615f55" opacity=".6" />)}
        {[[78, 67, 34], [113, 49, 43], [150, 63, 38], [132, 90, 34], [91, 94, 34], [62, 101, 24], [169, 99, 25]].map(([cx, cy, r], i) => <circle key={i} cx={cx} cy={cy} r={r} fill={i % 3 === 0 ? s.from : i % 3 === 1 ? s.via : "#b6d2aa"} opacity=".96" />)}
      </g>
    );
  }
  if (id === "ginkgo") {
    return (
      <g>
        <path d="M120 192 L119 88 M119 143 C97 125 82 107 69 84 M120 131 C141 111 156 91 171 67 M119 115 C107 96 101 78 99 57" fill="none" stroke="#765538" strokeWidth="10" strokeLinecap="round" />
        {[[68, 76, 40], [102, 61, 45], [142, 62, 44], [171, 78, 39], [119, 98, 39], [74, 107, 28], [166, 108, 29]].map(([cx, cy, r], i) => <circle key={i} cx={cx} cy={cy} r={r} fill={i % 3 === 0 ? "#efc34e" : i % 3 === 1 ? "#e4aa32" : "#f6d66f"} opacity=".97" />)}
        {[84, 108, 136, 156].map((x, i) => <path key={i} d={`M${x} ${61 + (i % 2) * 9} q8 8 16 0`} fill="none" stroke="#fff1b7" strokeWidth="3" strokeLinecap="round" opacity=".65" />)}
      </g>
    );
  }
  if (id === "sequoia") {
    return (
      <g>
        <path d="M108 203 L113 57 Q120 45 127 57 L132 203 Z" fill="#743f2d" />
        <path d="M113 95 C95 74 80 55 62 36 C83 50 100 62 117 77 M127 95 C145 74 160 55 178 36 C157 50 140 62 123 77 M113 127 C89 108 69 93 49 77 C75 86 97 98 118 109 M127 127 C151 108 171 93 191 77 C165 86 143 98 122 109" fill="none" stroke="#1e5d40" strokeWidth="15" strokeLinecap="round" />
        {[[120, 36, 34, 39], [120, 66, 46, 43], [120, 98, 57, 44]].map(([cx, cy, rx, ry], i) => <ellipse key={i} cx={cx} cy={cy} rx={rx} ry={ry} fill={i === 0 ? "#397b59" : i === 1 ? "#2e6d4f" : "#245d44"} />)}
        {[[101, 51, 3], [134, 78, 3], [94, 105, 3], [147, 113, 3]].map(([x, y, r], i) => <circle key={i} cx={x} cy={y} r={r} fill="#b5d8bd" opacity=".7" />)}
      </g>
    );
  }
  if (id === "oak") {
    return (
      <g>
        <path d="M120 194 C116 157 124 128 120 92 M119 144 C97 125 82 107 69 88 M120 133 C141 113 158 93 175 72" fill="none" stroke="#604735" strokeWidth="15" strokeLinecap="round" />
        {[[72, 85, 43], [108, 67, 50], [149, 69, 48], [174, 99, 40], [121, 107, 48], [66, 112, 33], [174, 124, 32]].map(([cx, cy, r], i) => <circle key={i} cx={cx} cy={cy} r={r} fill={i % 3 === 0 ? s.from : i % 3 === 1 ? s.via : "#7caf79"} opacity=".97" />)}
        {[[88, 81], [121, 60], [150, 85], [103, 114], [157, 112]].map(([x, y], i) => <path key={i} d={`M${x - 7} ${y} q7 -8 14 0`} fill="none" stroke={s.accent} strokeWidth="3" strokeLinecap="round" opacity=".55" />)}
      </g>
    );
  }
  return <g transform={`scale(${scale})`}><circle cx="120" cy="110" r="50" fill="#5e9a62" /></g>;
}

export function TreeArt({ speciesId, growth = 1, className = "" }: { speciesId: string; growth?: number; className?: string }) {
  const rawId = useId();
  const id = rawId.replace(/[^a-zA-Z0-9]/g, "");
  const clamped = Math.max(0.08, Math.min(1.25, growth));
  const scale = 0.58 + Math.min(1, clamped) * 0.42;
  const style = speciesStyle[speciesId] ?? speciesStyle.oak;
  return (
    <svg viewBox="0 0 240 245" className={className} role="img" aria-label={`${speciesId} tree`}>
      <defs>
        <radialGradient id={`halo-${id}`} cx="50%" cy="46%" r="52%"><stop offset="0" stopColor={style.from} stopOpacity=".32" /><stop offset="1" stopColor={style.from} stopOpacity="0" /></radialGradient>
        <linearGradient id={`hill-${id}`} x1="0" x2="0" y1="0" y2="1"><stop stopColor={style.via} stopOpacity=".3" /><stop offset="1" stopColor={style.to} stopOpacity=".05" /></linearGradient>
      </defs>
      <circle cx="120" cy="122" r="116" fill={`url(#halo-${id})`} />
      <path d="M12 222 Q120 172 228 222 L228 245 L12 245 Z" fill={`url(#hill-${id})`} />
      <ellipse cx="120" cy="222" rx="54" ry="8" fill="#173d2a" opacity=".12" />
      <g transform={`translate(120 222) scale(${scale}) translate(-120 -222)`}>
        <Foliage id={speciesId} />
        <ellipse cx="120" cy="211" rx="49" ry="7" fill="#173d2a" opacity=".11" />
      </g>
      {growth > 1 && [[40, 66], [197, 43], [207, 142], [34, 160]].map(([x, y], i) => <circle key={i} cx={x} cy={y} r={i % 2 ? 2.2 : 1.8} fill={style.via} opacity=".6" />)}
    </svg>
  );
}

export function ForestBanner({ speciesId }: { speciesId: string }) {
  const s = speciesStyle[speciesId] ?? speciesStyle.oak;
  return <div className="h-1.5 w-full rounded-full" style={{ background: `linear-gradient(90deg, ${s.from}, ${s.via}, ${s.to})` }} />;
}
