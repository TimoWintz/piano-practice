// Calls into the Rust side. Outside Tauri (a plain browser on the dev
// server) a mock backend built from test fixtures stands in, so the
// window can be tried and tested without a piano.

import type {
  Action,
  Arrangement,
  CaptureEvent,
  ItemChange,
  Home,
  Library,
  LibraryPiece,
  PieceStatusChange,
  PieceView,
  Ports,
  Profiles,
  Query,
  Saved,
  SegmentView,
  SessionView,
  Slip,
  TakeRequest,
  TakeResult,
  TakeSummary,
  Rating,
  ReportSaved,
  Review,
} from "./types";

export interface TakeHandlers {
  event(e: CaptureEvent): void;
  saved(s: Saved): void;
  error(message: string): void;
}

export interface Backend {
  library(): Promise<Library>;
  /** The pieces of the library last fetched to list, in order. */
  arrangeLibrary(query: Query): Promise<Arrangement>;
  addPiece(id: string): Promise<void>;
  /** Put a segment away with its variants; its takes are kept. */
  archiveSegment(id: number): Promise<ItemChange>;
  /** Bring an archived segment back, with its variants. */
  restoreSegment(id: number): Promise<ItemChange>;
  /** Give a segment another target tempo; its variants follow. */
  setTargetTempo(id: number, bpm: number): Promise<ItemChange>;
  /** Whether Auto schedule practises a piece of the library. */
  setPieceStatus(pieceId: number, status: LibraryPiece["status"]): Promise<PieceStatusChange>;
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
  /** Save the player's review of a take; a null rating agrees with the evaluator's. */
  reviewTake(takeId: number, rating: Rating | null, disputed: number[], missed: Slip[]): Promise<Review>;
  /** Write a take's report, with the player's comment, to a text file. */
  reportTake(takeId: number, comment: string): Promise<ReportSaved>;
  /** Open the folder of reports in the file manager. */
  openReports(): Promise<void>;
  profiles(): Promise<Profiles>;
  /** Open another profile: its pieces, segments and takes. */
  switchProfile(id: string): Promise<Profiles>;
  /** Make a profile with nothing added yet, and open it. */
  createProfile(name: string): Promise<Profiles>;
  renameProfile(id: string, name: string): Promise<Profiles>;
  /** Subscribe to the running take's events. */
  onTake(h: TakeHandlers): Promise<void>;
  /** Auto schedule's home: repertoire health and weekly minutes. */
  autoHome(): Promise<Home>;
  /** Start an Auto-schedule session of so many minutes. */
  sessionStart(minutes: number): Promise<SessionView>;
  /** The session under way, if any. */
  sessionView(): Promise<SessionView | null>;
  /** A take saved, or an escape hatch used, in the session. */
  sessionAct(action: Action): Promise<SessionView>;
  sessionFinish(): Promise<void>;
}

async function tauriBackend(): Promise<Backend> {
  const { invoke } = await import("@tauri-apps/api/core");
  const { listen } = await import("@tauri-apps/api/event");
  return {
    library: () => invoke("library"),
    arrangeLibrary: (query) => invoke("arrange_library", { query }),
    addPiece: (id) => invoke("add_piece", { id }),
    archiveSegment: (id) => invoke("archive_segment", { id }),
    restoreSegment: (id) => invoke("restore_segment", { id }),
    setTargetTempo: (id, bpm) => invoke("set_target_tempo", { id, bpm }),
    setPieceStatus: (pieceId, status) => invoke("set_piece_status", { pieceId, status }),
    previewPiece: (id) => invoke("preview_piece", { id }),
    segment: (id) => invoke("get_segment", { id }),
    ports: () => invoke("midi_ports"),
    startTake: (req) => invoke("start_take", { req }),
    stopTake: () => invoke("stop_take"),
    playKey: (bytes) => invoke("virtual_midi", { bytes }),
    takes: (segment) => invoke("takes", { segment }),
    takeResult: (takeId) => invoke("take_result", { takeId }),
    reviewTake: (takeId, rating, disputed, missed) => invoke("review_take", { takeId, rating, disputed, missed }),
    reportTake: (takeId, comment) => invoke("report_take", { takeId, comment }),
    openReports: () => invoke("open_reports"),
    profiles: () => invoke("profiles"),
    switchProfile: (id) => invoke("switch_profile", { id }),
    createProfile: (name) => invoke("create_profile", { name }),
    renameProfile: (id, name) => invoke("rename_profile", { id, name }),
    autoHome: () => invoke("auto_home"),
    sessionStart: (minutes) => invoke("session_start", { minutes }),
    sessionView: () => invoke("session_view"),
    sessionAct: (action) => invoke("session_act", { action }),
    sessionFinish: () => invoke("session_finish"),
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
