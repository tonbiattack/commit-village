import { describe, expect, it } from "vitest";
import { villagerLook } from "./appearance";

describe("villagerLook", () => {
  it("is deterministic for the same villager", () => {
    const agent = { id: 7, name: "Claude", job: "scholar", level: 4 };
    expect(villagerLook(agent)).toEqual(villagerLook(agent));
  });

  it("changes when the id or name changes", () => {
    const base = villagerLook({ id: 1, name: "Claude", job: "artisan", level: 1 });
    const otherId = villagerLook({ id: 2, name: "Claude", job: "artisan", level: 1 });
    const otherName = villagerLook({ id: 1, name: "Codex", job: "artisan", level: 1 });
    expect(otherId).not.toEqual(base);
    expect(otherName).not.toEqual(base);
  });

  it("spreads colors, hairstyles and builds across a village", () => {
    const looks = Array.from({ length: 40 }, (_, index) =>
      villagerLook({ id: index + 1, name: `v${index}`, job: "artisan", level: 1 }),
    );
    expect(new Set(looks.map((look) => JSON.stringify(look))).size).toBe(40);
    expect(new Set(looks.map((look) => look.coat)).size).toBeGreaterThanOrEqual(7);
    expect(new Set(looks.map((look) => look.hairStyle)).size).toBeGreaterThanOrEqual(5);
    expect(new Set(looks.map((look) => look.skin)).size).toBeGreaterThanOrEqual(4);
    expect(new Set(looks.map((look) => look.hat)).size).toBe(2);
    for (const look of looks) {
      expect(look.height).toBeGreaterThanOrEqual(0.94);
      expect(look.height).toBeLessThan(1.08);
    }
  });

  it("gives each profession a recognizable hat and accessory", () => {
    for (let index = 0; index < 12; index += 1) {
      const base = { id: index + 1, name: `worker${index}`, level: 1 };
      const scholar = villagerLook({ ...base, job: "scholar" });
      expect(scholar.hat).toBe("scholar");
      expect(scholar.accessory).toBe("glasses");

      const explorer = villagerLook({ ...base, job: "explorer" });
      expect(explorer.hat).toBe("explorer");
      expect(["scarf", "satchel"]).toContain(explorer.accessory);

      const artisan = villagerLook({ ...base, job: "artisan" });
      expect(["bandana", "cap"]).toContain(artisan.hat);
      expect(["apron", "none"]).toContain(artisan.accessory);
    }
  });

  it("keeps the look stable across levels", () => {
    const young = villagerLook({ id: 3, name: "Mint", job: "explorer", level: 1 });
    const veteran = villagerLook({ id: 3, name: "Mint", job: "explorer", level: 15 });
    expect(veteran).toEqual(young);
  });
});
