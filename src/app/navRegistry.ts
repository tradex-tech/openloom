import type { LucideIcon } from "lucide-react";
import { Cpu, HardDrive, Layers, MessageSquare, Network, Settings } from "lucide-react";

export type NavId = "chat" | "studio" | "models" | "hardware" | "gateway" | "settings";

export interface NavEntry {
  id: NavId;
  labelKey: string;
  icon: LucideIcon;
}

/**
 * Primary top-bar navigation tabs (Settings lives behind the top-right gear icon).
 */
export const PRIMARY_NAV_ITEMS: ReadonlyArray<NavEntry> = [
  { id: "chat", labelKey: "nav.chat", icon: MessageSquare },
  { id: "studio", labelKey: "nav.studio", icon: Layers },
  { id: "models", labelKey: "nav.models", icon: HardDrive },
  { id: "hardware", labelKey: "nav.hardware", icon: Cpu },
  { id: "gateway", labelKey: "nav.gateway", icon: Network },
];

/**
 * Full navigation registry including top-right utility views.
 */
export const NAV_ITEMS: ReadonlyArray<NavEntry> = [
  ...PRIMARY_NAV_ITEMS,
  { id: "settings", labelKey: "nav.settings", icon: Settings },
];
