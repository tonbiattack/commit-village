import type { BuildingKind } from "./types";

/** Keep in sync with `KINDS` in `src-tauri/src/kinds.rs`. */
export const KIND_OPTIONS: ReadonlyArray<{ value: BuildingKind; label: string }> = [
  { value: "home", label: "住宅" },
  { value: "workshop", label: "工房" },
  { value: "shop", label: "商店" },
  { value: "arcade", label: "遊技場" },
];

export function kindLabel(kind: BuildingKind): string {
  return KIND_OPTIONS.find((option) => option.value === kind)?.label ?? "住宅";
}
