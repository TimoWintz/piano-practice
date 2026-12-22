import { describe, expect, it } from "vitest";
import { mockBackend } from "./mock";

// The browser preview's Auto schedule, as the end-to-end test drives it.
describe("mock Auto schedule", () => {
  it("starts empty while every piece is paused", async () => {
    const b = mockBackend();
    const home = await b.autoHome();
    expect(home.empty).toBe("all_paused");
    expect(home.budgets).toEqual([10, 15, 20, 30]);
    const v = await b.sessionStart(10);
    expect(v.step).toBeNull();
    expect(v.end).toBe("nothing_to_offer");
    expect(v.suggest_activate).toBe(true);
  });

  it("runs a session: opener, skip, tempo, step down, then dry", async () => {
    const b = mockBackend();
    const lib = await b.library();
    const minuet = lib.pieces.find((p) => p.title.startsWith("Minuet in G"))!;
    await b.setPieceStatus(minuet.piece_id!, "active");
    expect((await b.autoHome()).empty).toBeNull();

    let v = await b.sessionStart(10);
    expect(v.step?.phase).toBe("opener");
    expect(v.step?.cold).toBe(true);
    await expect(b.sessionStart(0)).rejects.toThrow("between a minute");

    // A skip moves on, and lasts the day.
    const skipped = v.step!.base_id;
    v = await b.sessionAct({ action: "skip" });
    expect(v.step?.base_id).not.toBe(skipped);
    expect(v.step?.wait_mode).toBe(true);
    expect(v.skipped).toBe(1);

    // A tempo change re-plans the same segment at its new target.
    const target = v.step!.target_bpm;
    v = await b.sessionAct({ action: "tempo", bpm: target + 2 });
    expect(v.step?.target_bpm).toBe(target + 2);
    v = await b.sessionAct({ action: "step_down" });
    expect(v.step?.reason).toContain("(chosen)");
    await expect(b.sessionAct({ action: "choose", hands: "both", tempo_percent: 70 })).rejects.toThrow();

    // Everything skipped: the session runs dry, with no extras of skipped items.
    v = await b.sessionAct({ action: "skip" });
    expect(v.step).toBeNull();
    expect(v.end).toBe("nothing_to_offer");
    expect(v.message).toBe("All caught up for today.");
    expect(v.extras).toEqual([]);
    await expect(b.sessionAct({ action: "extra", base_id: skipped, kind: "play_through" })).rejects.toThrow("no longer on offer");

    // The next session that day keeps the skips.
    await b.sessionFinish();
    expect(await b.sessionView()).toBeNull();
    expect((await b.autoHome()).skipped_today).toBe(2);
  });
});
