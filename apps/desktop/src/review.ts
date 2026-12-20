// A take's report beside the score, as the backend words it
// (practice::report::ReportView), and the player's correction of its grade.
// Report writes the take, its report, the player's grade and a comment to
// a text file for further analysis (practice::take_report).

import { continueButton } from "./auto";
import { GRADE_LABEL, h } from "./dom";
import { refreshLibrary } from "./library";
import { renderPanel } from "./panel";
import type { Phase, ReportDraft, ReviewState } from "./phase";
import { refreshTakes, selectSegment } from "./practice";
import type { ScoreTarget } from "./score";
import { fail, inSession, nav, navIs, navNow, score, setPhase, state } from "./state";
import { startTake } from "./take";
import { tempoChart } from "./tempochart";
import type { Rating, ReportView, Review, Saved, TakeResult } from "./types";

/** The grades a player can give a take instead of the evaluator's. */
export const RATINGS: { rating: Rating; label: string; hint: string }[] = [
  { rating: "again", label: "Again", hint: "stopped, restarted, or below the passing standard" },
  { rating: "hard", label: "Hard", hint: "passed, with slips, hesitation or a slow tempo" },
  { rating: "good", label: "Good", hint: "clean at the target tempo" },
  { rating: "easy", label: "Easy", hint: "clean, above the target tempo, even" },
];

export async function openTake(id: number) {
  await showReport(id, null);
}

export async function showReport(takeId: number, saved: Saved | null) {
  let gen = nav();
  try {
    const result = await state.api.takeResult(takeId);
    if (!navIs(gen)) return;
    if (state.view && result.take.segment_id !== state.view.segment_id) {
      if (!(await selectSegment(result.take.segment_id))) return;
      gen = navNow();
    }
    score.setResults(result.view.marks, result.view.markers);
    setPhase({ kind: "report", result, saved, review: reviewState(result), draft: reportDraft() });
    await refreshTakes();
    if (!navIs(gen)) return;
    await refreshLibrary();
  } catch (e) {
    if (!navIs(gen)) return;
    // An ungraded take goes from "Grading…" straight here: without a
    // report, back to the segment rather than stuck in the take's view.
    if (state.phase.kind === "saving") setPhase({ kind: "ready" });
    fail(e);
  }
}

/** The grade and what to do next first; the findings after; the rest folded. */
export function reportPanel(p: Extract<Phase, { kind: "report" }>): Node[] {
  const r = p.result;
  const e = r.evaluation;
  const view = r.view;
  const out: Node[] = [];
  const grade = e.outcome.status === "graded" ? e.outcome.rating : "ungraded";
  out.push(
    h(
      "div",
      { class: `verdict grade-${grade}` },
      h("div", { class: "verdict-grade" }, GRADE_LABEL[grade]),
      h("div", { class: "verdict-why" }, e.outcome.status === "graded" ? e.outcome.reasons.join("; ") : e.outcome.reason),
    ),
    h("p", { class: "summary" }, view.summary),
  );
  const rv = p.review;
  if (rv) out.push(reviewStatus(rv));
  out.push(...reportSection(p, grade));
  out.push(
    inSession()
      ? // In a session the planner picks what comes next.
        // (no Record again: Continue offers the item again if its block
        // goes on, with the step's own options)
        h("div", { class: "row" }, continueButton())
      : h(
          "div",
          { class: "row" },
          h("button", { class: "record", onclick: () => void startTake(), title: "Space" }, h("span", { class: "dot" }), "Record again"),
          h("button", { class: "ghost", onclick: () => (score.setResults([], []), setPhase({ kind: "ready" })) }, "Done"),
        ),
  );
  const pitch = view.findings.filter((f) => f.section === "notes");
  const flow = view.findings.filter((f) => f.section === "flow");
  for (const [title, list] of [
    ["Notes", pitch],
    ["Flow", flow],
  ] as const) {
    if (!list.length) continue;
    out.push(
      h("h3", {}, title),
      h(
        "ul",
        { class: "findings" },
        ...list.map((f) =>
          h(
            "li",
            {},
            h(
              "button",
              { class: `finding finding-${f.kind}`, "data-finding": String(f.index), onclick: () => score.flash(f.note !== null ? { note: f.note } : { finding: f.index }) },
              h("span", { class: "where" }, f.place, f.hand ? ` · ${f.hand}` : ""),
              h("span", {}, f.text),
            ),
          ),
        ),
      ),
    );
  }
  if (e.outcome.status === "graded") out.push(...tempoSection(view));
  const cold =
    r.take.mode === "cold"
      ? r.take.cold_review
        ? p.saved
          ? "This counts as today's cold review."
          : `This was the cold review of ${r.take.practice_day}.`
        : `Not a cold review${p.saved?.cold_note ? `: ${p.saved.cold_note}` : ""}.`
      : null;
  out.push(
    h(
      "details",
      { class: "full" },
      h("summary", {}, "Timing and details"),
      h("p", { class: "muted small" }, `Take ${r.take.id} · ${r.take.practice_day} · ${r.take.mode === "cold" ? "cold attempt" : "practice"}`),
      cold ? h("p", { class: "small" }, cold) : null,
      h("ul", { class: "plain" }, ...view.details.map((t) => h("li", {}, t))),
      h("pre", {}, r.report),
    ),
  );
  return out;
}

/** The tempo along the take and how even it was, with the most uneven onset. */
export function tempoSection(view: ReportView): Node[] {
  const v = view.chart;
  const flash = (note: number | null) => note !== null && score.flash({ note });
  const worst = v?.offsets[v.worst];
  const out: (Node | null)[] = [
    h("h3", {}, "Tempo"),
    v ? h("div", { class: "tempo" }, tempoChart(v, (pt) => flash(pt.note))) : null,
    h("ul", { class: "plain small" }, ...view.tempo.map((t) => h("li", {}, t))),
    worst && worst.note !== null
      ? h("button", { class: "ghost uneven", onclick: () => flash(worst.note), title: "Show it on the score" }, `Most uneven: ${worst.text}`)
      : null,
  ];
  return out.filter((n): n is Node => n !== null);
}

export function reviewState(r: TakeResult): ReviewState | null {
  const o = r.evaluation.outcome;
  if (o.status !== "graded") return null;
  const v = r.review;
  return {
    rating: v && v.rating !== o.rating ? v.rating : null,
    saving: false,
    again: false,
  };
}

/**
 * Save the grade as it stands, as a new snapshot of the review. One save at
 * a time: a change made while one is on its way goes in the next, so
 * snapshots are appended in the order they were made. A failed save puts the
 * grade back as it was last saved.
 */
/** The review being saved, if any: a change of profile waits for it, since
 * take ids belong to the profile open when it started. */
let pendingReview: Promise<void> | null = null;

/** The review being saved, if any. */
export function reviewSaving(): Promise<void> | null {
  return pendingReview;
}

export async function saveReview(p: Extract<Phase, { kind: "report" }>) {
  const rv = p.review;
  if (!rv) return;
  if (rv.saving) {
    rv.again = true;
    renderPanel();
    return;
  }
  rv.saving = true;
  renderPanel();
  const run = (async () => {
    let failed = false;
    try {
      do {
        rv.again = false;
        const saved: Review = await state.api.reviewTake(p.result.take.id, rv.rating);
        p.result.review = saved;
      } while (rv.again);
    } catch (e) {
      const last = reviewState(p.result);
      if (last) rv.rating = last.rating;
      rv.again = false;
      failed = true;
      fail(e);
    } finally {
      rv.saving = false;
      if (state.phase === p) {
        // Saved as shown: only the status line changes, so the panel is not
        // drawn again under the player (who may be typing a comment by now).
        // Put back as it was: drawn again.
        const status = document.querySelector("#panel .review-status");
        if (!failed && status) status.replaceWith(reviewStatus(rv));
        else renderPanel();
      }
    }
  })();
  pendingReview = run;
  await run;
  if (pendingReview === run) pendingReview = null;
}

/** Whether the player has corrected the grade, and that they can. */
export function reviewStatus(rv: ReviewState): Node {
  const status = rv.saving
    ? "Saving your grade…"
    : rv.rating
      ? `Your grade is saved: you would give it ${GRADE_LABEL[rv.rating]}.`
      : "Wrong grade? Report the take and give your own.";
  return h("p", { class: "muted small review-status" }, status);
}

export function reportDraft(): ReportDraft {
  return { open: false, comment: "", saving: false, saved: null };
}

/**
 * Report: the grade the player would give (saved at once as a correction,
 * which scheduling uses), a comment, and a button that writes the take, its
 * report and both to a text file.
 */
export function reportSection(p: Extract<Phase, { kind: "report" }>, grade: string): Node[] {
  const d = p.draft;
  const rv = p.review;
  if (!d.open) {
    return [
      h(
        "div",
        { class: "row" },
        h("button", { class: "ghost", onclick: () => ((d.open = true), renderPanel()) }, "Report"),
        d.saved ? h("span", { class: "muted small" }, "Report saved.") : null,
      ),
    ];
  }
  const out: Node[] = [
    h("h3", { id: "report-title" }, "Report this take"),
    h("p", { class: "muted small" }, "Saves the recording, this report and your comment to a text file, to look into later."),
  ];
  if (rv) {
    const chosen = rv.rating ?? (grade as Rating);
    out.push(
      h("p", { class: "small" }, "What grade would you give it? (optional)"),
      h("p", { class: "muted small" }, "A grade you pick is saved at once as a correction, even if you close this."),
      h(
        "div",
        { class: "ratings", role: "radiogroup", "aria-label": "Your grade" },
        ...RATINGS.map((x) =>
          h(
            "button",
            {
              class: `rating grade-${x.rating}${chosen === x.rating ? " chosen" : ""}`,
              role: "radio",
              "aria-checked": String(chosen === x.rating),
              onclick: () => {
                rv.rating = x.rating === grade ? null : x.rating;
                void saveReview(p);
              },
            },
            h("strong", {}, x.label),
            h("small", {}, x.hint),
          ),
        ),
      ),
    );
  }
  out.push(
    h("label", { class: "small report-label", for: "report-comment" }, "Comment"),
    h(
      "textarea",
      {
        id: "report-comment",
        class: "report-comment",
        rows: 4,
        placeholder: "What went wrong, or what the evaluator got wrong",
        oninput: (e: Event) => (d.comment = (e.target as HTMLTextAreaElement).value),
      },
      d.comment,
    ),
    h(
      "div",
      { class: "row" },
      h("button", { class: "primary", disabled: d.saving, onclick: () => void saveReport(p) }, d.saving ? "Saving…" : "Save report"),
      h("button", { class: "ghost", onclick: () => ((d.open = false), renderPanel()) }, "Close"),
    ),
  );
  if (d.saved) {
    out.push(
      h(
        "div",
        { class: "notice with-action report-saved" },
        h("span", {}, "Saved to ", h("code", {}, d.saved.path)),
        h("button", { class: "ghost", onclick: () => void state.api.openReports().catch(fail) }, "Open folder"),
      ),
    );
  }
  return out;
}

/** Write the report, once the grade being saved is in the log. */
export async function saveReport(p: Extract<Phase, { kind: "report" }>) {
  const d = p.draft;
  if (d.saving) return;
  d.saving = true;
  renderPanel();
  try {
    await reviewSaving();
    d.saved = await state.api.reportTake(p.result.take.id, d.comment);
  } catch (e) {
    fail(e);
  } finally {
    d.saving = false;
    if (state.phase === p) renderPanel();
  }
}

/** A coloured note or marker tapped on the score: show its finding in the
 * report, since the score's own tooltips need a mouse. */
export function onMark(target: ScoreTarget) {
  const p = state.phase;
  if (p.kind !== "report") return;
  // In repeated bars a written note can have a finding on each pass: light them all.
  const els = p.result.view.findings.flatMap((f) => {
    const hit = "note" in target ? f.note === target.note : f.index === target.finding;
    const el = hit ? document.querySelector<HTMLElement>(`#panel .finding[data-finding="${f.index}"]`) : null;
    return el ? [el] : [];
  });
  if (!els.length) return;
  for (const lit of document.querySelectorAll("#panel .finding.lit")) lit.classList.remove("lit");
  els[0].scrollIntoView({ block: "nearest", behavior: "smooth" });
  // Restart the animation.
  void els[0].offsetWidth;
  for (const el of els) el.classList.add("lit");
}
