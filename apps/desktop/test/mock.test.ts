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
});
