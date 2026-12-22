import { describe, expect, it } from "vitest";
import { mockBackend } from "./mock";

describe("the mock backend's segment and piece settings", () => {
  it("retimes a segment, not a variant, and keeps its tempo while archived", async () => {
    const b = mockBackend();
    const lib = await b.library();
    const group = lib.pieces.flatMap((p) => p.groups).find((g) => g.variants.length > 1)!;
    const variant = group.variants.find((v) => v.parent_id === group.id)!;

    await expect(b.setTargetTempo(variant.id, 50)).rejects.toThrow("follow that segment's");
    await expect(b.setTargetTempo(group.id, Infinity)).rejects.toThrow("positive number");

    const c = await b.setTargetTempo(group.id, 120);
    expect(c.target_bpm).toBe(120);
    const archived = await b.archiveSegment(group.id);
    expect(archived.archived).toBe(true);
    expect(archived.target_bpm).toBe(120);
    await expect(b.restoreSegment(variant.id)).rejects.toThrow("restore that segment first");
    const back = await b.restoreSegment(group.id);
    expect([back.was_archived, back.archived, back.target_bpm]).toEqual([true, false, 120]);
  });

  it("gives a piece added in the preview an id to set its status by", async () => {
    const b = mockBackend();
    const before = (await b.library()).pieces.find((p) => !p.added && p.id !== null)!;
    expect(before.piece_id).toBeNull();
    await b.addPiece(before.id!);
    const added = (await b.library()).pieces.find((p) => p.id === before.id)!;
    expect(added.piece_id).not.toBeNull();
    expect(added.status).toBe("paused");
    const c = await b.setPieceStatus(added.piece_id!, "active");
    expect([c.before, c.status]).toEqual(["paused", "active"]);
    expect((await b.library()).pieces.find((p) => p.id === before.id)!.status).toBe("active");
  });

  it("adds a piece with the segments the app would give it", async () => {
    const b = mockBackend();
    const id = "satie-gymnopedie-1";
    const preview = await b.previewPiece(id);
    expect((await b.library()).pieces.find((p) => p.id === id)!.groups).toEqual([]);
    await b.addPiece(id);
    const added = (await b.library()).pieces.find((p) => p.id === id)!;
    expect(added.groups.map((g) => g.spec)).toEqual(preview.segments.map((s) => s.spec));
    const view = await b.segment(added.groups[0].id);
    expect(view.title).toBe(preview.title);
    expect(view.xml).toBe(preview.xml);
    await expect(b.addPiece("no-such-piece")).rejects.toThrow("no piece");
  });

  it("gives a segment's view its target tempo, and its variants theirs", async () => {
    const b = mockBackend();
    const group = (await b.library()).pieces.flatMap((p) => p.groups).find((g) => g.variants.some((v) => v.tempo_percent === 60))!;
    const slow = group.variants.find((v) => v.tempo_percent === 60)!;
    const before = await b.segment(group.id);
    const beforeSlow = await b.segment(slow.id);
    await b.setTargetTempo(group.id, before.target_bpm * 2);
    const after = await b.segment(group.id);
    expect(after.target_bpm).toBe(before.target_bpm * 2);
    expect(after.cue.target_bpm).toBe(after.target_bpm);
    // Twice the tempo: every time in the cue halves.
    expect(after.cue.beat).toBeCloseTo(before.cue.beat / 2);
    expect(after.cue.length).toBeCloseTo(before.cue.length / 2);
    expect(after.cue.bars.map((x) => x.start)).toEqual(before.cue.bars.map((x) => expect.closeTo(x.start / 2)));
    const afterSlow = await b.segment(slow.id);
    expect(afterSlow.target_bpm).toBe(Math.round((after.target_bpm * 60) / 100));
    expect(afterSlow.cue.length).toBeCloseTo((beforeSlow.cue.length * beforeSlow.target_bpm) / afterSlow.target_bpm);
  });
});

describe("the mock backend after a reload", () => {
  /** A tab's sessionStorage. */
  const tab = () => {
    const items = new Map<string, string>();
    return { getItem: (k: string) => items.get(k) ?? null, setItem: (k: string, v: string) => void items.set(k, v) };
  };

  it("finds the profiles, pieces and settings where they were", async () => {
    const storage = tab();
    const b = mockBackend(storage);
    await b.createProfile("Anna");
    await b.addPiece("bach-prelude-in-c");
    const [group, other] = (await b.library()).pieces.find((p) => p.id === "bach-prelude-in-c")!.groups;
    await b.setTargetTempo(group.id, 77);
    await b.archiveSegment(other.id);

    const again = mockBackend(storage);
    expect((await again.profiles()).current).toBe("anna");
    const found = await again.library();
    expect(found.pieces.find((p) => p.id === "bach-prelude-in-c")!.archived).toHaveLength(1);
    expect({ ...found, version: 0 }).toEqual({ ...(await b.library()), version: 0 });
    expect((await again.segment(group.id)).target_bpm).toBe(77);
    // Another tab starts afresh.
    expect((await mockBackend(tab()).profiles()).current).toBe("default");
  });

  it("finds the Auto-schedule session under way", async () => {
    const storage = tab();
    const b = mockBackend(storage);
    const minuet = (await b.library()).pieces.find((p) => p.title.startsWith("Minuet in G"))!;
    await b.setPieceStatus(minuet.piece_id!, "active");
    await b.sessionStart(10);
    const v = await b.sessionAct({ action: "skip" });

    const again = mockBackend(storage);
    const found = await again.sessionView();
    expect(found).toEqual({ ...v, remaining_secs: expect.any(Number) });
    expect(found!.remaining_secs).toBeLessThanOrEqual(v.remaining_secs);
    expect((await again.sessionAct({ action: "skip" })).skipped).toBe(2);
    await again.sessionFinish();
    expect(await mockBackend(storage).sessionView()).toBeNull();
  });

  it("starts afresh from what it cannot read", async () => {
    for (const kept of ["{not json", JSON.stringify({ open: "anna", profiles: [] }), JSON.stringify({ version: 1, open: "x", versions: 0, madeUpIds: 0, profiles: [{ recorded: [99] }] })]) {
      const storage = tab();
      storage.setItem("mock-backend", kept);
      expect((await mockBackend(storage).profiles()).current).toBe("default");
    }
  });

  it("keeps nothing on a call that changes nothing", async () => {
    const writes: string[] = [];
    const storage = { getItem: () => null, setItem: (k: string) => void writes.push(k) };
    const b = mockBackend(storage);
    const lib = await b.library();
    await b.segment(lib.pieces.flatMap((p) => p.groups)[0].id);
    await b.profiles();
    expect(writes).toEqual([]);
    await b.createProfile("Anna");
    expect(writes).toHaveLength(1);
  });
});

describe("the mock backend's call log", () => {
  it("logs the window's calls, not its own between them", async () => {
    const b = mockBackend();
    const minuet = (await b.library()).pieces.find((p) => p.title.startsWith("Minuet in G"))!;
    await b.setPieceStatus(minuet.piece_id!, "active");
    await b.sessionStart(10);
    await b.sessionAct({ action: "skip" });
    const v = await b.sessionAct({ action: "tempo", bpm: 70 });
    expect(v.step?.target_bpm).toBe(70);
    const methods = (globalThis as { mock?: { calls: { method: string }[] } }).mock!.calls.map((c) => c.method);
    expect(methods).toEqual(["library", "setPieceStatus", "sessionStart", "sessionAct", "sessionAct"]);
  });
});
