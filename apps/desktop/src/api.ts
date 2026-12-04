// Calls into the Rust side. Outside Tauri (a plain browser on the dev
// server) a mock backend built from test fixtures stands in, so the
// window can be tried and tested without a piano.

import type {
  CaptureEvent,
  Library,
  PieceView,
  Ports,
  Saved,
  SegmentView,
  Slip,
  TakeRequest,
  TakeResult,
  TakeSummary,
  Rating,
} from "./types";

export interface TakeHandlers {
  event(e: CaptureEvent): void;
  saved(s: Saved): void;
  error(message: string): void;
}

export interface Backend {
  library(): Promise<Library>;
  addPiece(id: string): Promise<void>;
  /** A repertoire piece's score and segments, before it is added. */
  previewPiece(id: string): Promise<PieceView>;
  segment(id: number): Promise<SegmentView>;
  ports(): Promise<Ports>;
  startTake(req: TakeRequest): Promise<void>;
  stopTake(): Promise<void>;
  /** A MIDI message from the virtual piano during a keyboard take. */
  playKey(bytes: number[]): Promise<void>;
  takes(segment: number): Promise<TakeSummary[]>;
  takeResult(takeId: number): Promise<TakeResult>;
  saveLabel(takeId: number, rating: Rating, events: Slip[]): Promise<boolean>;
  /** Subscribe to the running take's events. */
  onTake(h: TakeHandlers): Promise<void>;
}

async function tauriBackend(): Promise<Backend> {
  const { invoke } = await import("@tauri-apps/api/core");
  const { listen } = await import("@tauri-apps/api/event");
  return {
    library: () => invoke("library"),
    addPiece: (id) => invoke("add_piece", { id }),
    previewPiece: (id) => invoke("preview_piece", { id }),
    segment: (id) => invoke("get_segment", { id }),
    ports: () => invoke("midi_ports"),
    startTake: (req) => invoke("start_take", { req }),
    stopTake: () => invoke("stop_take"),
    playKey: (bytes) => invoke("virtual_midi", { bytes }),
    takes: (segment) => invoke("takes", { segment }),
    takeResult: (takeId) => invoke("take_result", { takeId }),
    saveLabel: (takeId, rating, events) => invoke("save_label", { takeId, rating, events }),
    async onTake(h) {
      await listen<CaptureEvent>("take:event", (e) => h.event(e.payload));
      await listen<Saved>("take:saved", (e) => h.saved(e.payload));
      await listen<string>("take:error", (e) => h.error(e.payload));
    },
  };
}

export async function backend(): Promise<Backend> {
  if ("__TAURI_INTERNALS__" in window) return tauriBackend();
  if (import.meta.env.DEV) {
    const { mockBackend } = await import("../test/mock");
    return mockBackend();
  }
  throw new Error("This page runs inside the Piano Practice app.");
}
