// A take's report beside the score, as the backend words it
// (practice::report::ReportView), and the player's corrections of it: the
// grade, findings that were not mistakes, and slips the evaluator missed.

import { GRADE_LABEL, capitalize, h } from "./dom";
import { RATINGS, SLIP_KINDS, type ScoreSpot, addSlip, describeSlip, hasRepeats, slipAt } from "./label";
import { refreshLibrary } from "./library";
import { renderPanel } from "./panel";
import type { Phase, ReviewState } from "./phase";
import { refreshTakes, selectSegment } from "./practice";
import type { ScoreTarget } from "./score";
import { fail, nav, navIs, navNow, score, setPhase, state } from "./state";
import { startTake } from "./take";
import { tempoChart } from "./tempochart";
import type { Rating, ReportView, Review, Saved, Slip, TakeResult } from "./types";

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
    setPhase({ kind: "report", result, saved, review: reviewState(result) });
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
  if (r.label) {
    const agree = r.label.rating === grade;
    out.push(
      h(
        "p",
        { class: "small" },
        `You said ${GRADE_LABEL[r.label.rating]}${agree ? ", and so does the evaluator." : "."}`,
      ),
    );
  }
  const rv = p.review;
  if (rv) out.push(...gradeReview(p, rv, grade as Rating));
  out.push(
    h(
      "div",
      { class: "row" },
      h("button", { class: "record", onclick: () => void startTake(), title: "Space" }, h("span", { class: "dot" }), "Record again"),
      h("button", { class: "ghost", onclick: () => (score.setResults([], []), setPhase({ kind: "ready" })) }, "Done"),
    ),
  );
  const pitch = view.findings.filter((f) => f.section === "notes");
  const flow = view.findings.filter((f) => f.section === "flow");
  if (rv && (pitch.length || flow.length)) out.push(h("p", { class: "muted small" }, "Tap ✗ beside anything that was not a mistake."));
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
        ...list.map((f) => {
          const i = f.index;
          const disputed = rv?.disputed.includes(i) ?? false;
          const where = f.place;
          return h(
            "li",
            { class: disputed ? "disputed" : "" },
            h(
              "button",
              { class: `finding finding-${f.kind}`, "data-finding": String(i), onclick: () => score.flash(f.note !== null ? { note: f.note } : { finding: i }) },
              h("span", { class: "where" }, where, f.hand ? ` · ${f.hand}` : ""),
              h("span", {}, f.text),
            ),
            rv
              ? h(
                  "button",
                  {
                    class: "ghost dispute",
                    "aria-pressed": String(disputed),
                    "aria-label": `${f.text}, ${where}: not a mistake`,
                    title: disputed ? "It was a mistake after all" : "Not a mistake",
                    onclick: () => {
                      rv.disputed = disputed ? rv.disputed.filter((j) => j !== i) : [...rv.disputed, i].sort((x, y) => x - y);
                      void saveReview(p);
                    },
                  },
                  "✗",
                )
              : null,
          );
        }),
      ),
    );
  }
  if (rv) out.push(...missedReview(p, rv));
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
    disputed: v?.disputed ?? [],
    // The backend takes only these kinds (practice::labels::KINDS).
    missed: (v?.missed ?? []) as Slip[],
    gradeOpen: false,
    picking: false,
    slipKind: "pitch",
    pass: 1,
    message: null,
    saving: false,
    again: false,
  };
}

/**
 * Save the corrections as they stand, as a new snapshot of the review. One
 * save at a time: edits made while one is on its way go in the next, so
 * snapshots are appended in the order they were made. A failed save puts the
 * corrections back as they were last saved.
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
    try {
      do {
        rv.again = false;
        const saved: Review = await state.api.reviewTake(p.result.take.id, rv.rating, [...rv.disputed], [...rv.missed]);
        p.result.review = saved;
      } while (rv.again);
    } catch (e) {
      const last = reviewState(p.result);
      if (last) Object.assign(rv, { rating: last.rating, disputed: last.disputed, missed: last.missed });
      rv.again = false;
      fail(e);
    } finally {
      rv.saving = false;
      if (state.phase === p) renderPanel();
    }
  })();
  pendingReview = run;
  await run;
  if (pendingReview === run) pendingReview = null;
}

/** Whether the player agrees with the grade, and a way to say they do not. */
export function gradeReview(p: Extract<Phase, { kind: "report" }>, rv: ReviewState, grade: Rating): Node[] {
  const corrected = rv.rating !== null || rv.disputed.length > 0 || rv.missed.length > 0;
  const status = rv.saving
    ? "Saving your corrections…"
    : corrected
      ? `Your corrections are saved${rv.rating ? `: you would give it ${GRADE_LABEL[rv.rating]}` : ""}.`
      : "Anything wrong? Correct the grade or a finding below.";
  const out: Node[] = [h("p", { class: "muted small review-status" }, status)];
  if (!rv.gradeOpen && rv.rating === null) {
    out.push(h("div", { class: "row" }, h("button", { class: "ghost", onclick: () => ((rv.gradeOpen = true), renderPanel()) }, "Not the right grade?")));
    return out;
  }
  const chosen = rv.rating ?? grade;
  out.push(
    h("p", { class: "small" }, "What would you give it?"),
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
              rv.gradeOpen = rv.rating !== null;
              void saveReview(p);
            },
          },
          h("strong", {}, x.label),
          h("small", {}, x.hint),
        ),
      ),
    ),
  );
  return out;
}

/** Slips the evaluator did not find, placed by tapping the score. */
export function missedReview(p: Extract<Phase, { kind: "report" }>, rv: ReviewState): Node[] {
  const v = state.view!;
  const out: Node[] = [];
  if (rv.missed.length || rv.picking) out.push(h("h3", {}, "Missed by the evaluator"));
  if (!rv.picking) {
    out.push(h("div", { class: "row" }, h("button", { class: "ghost", onclick: () => ((rv.picking = true), renderPanel()) }, "Missed a slip?")));
  } else {
    out.push(
      h("p", { class: "muted small" }, "Choose what happened, then tap the note (or the bar) on the score."),
      h(
        "div",
        { class: "kinds", role: "radiogroup", "aria-label": "What happened" },
        ...SLIP_KINDS.map((k) =>
          h(
            "button",
            {
              class: `kind${rv.slipKind === k.kind ? " chosen" : ""}`,
              role: "radio",
              "aria-checked": String(rv.slipKind === k.kind),
              onclick: () => ((rv.slipKind = k.kind), renderPanel()),
            },
            k.label,
          ),
        ),
      ),
    );
    // Shown, not a tooltip: a finger has no hover.
    const hint = SLIP_KINDS.find((k) => k.kind === rv.slipKind)?.hint;
    if (hint) out.push(h("p", { class: "muted small kind-hint" }, `${capitalize(hint)}.`));
    if (hasRepeats(v)) {
      const passes = [...new Set(v.bars.filter((b) => b.passes.length > 1).flatMap((b) => b.passes))].sort((a, b) => a - b);
      if (passes.length && !passes.includes(rv.pass)) rv.pass = passes[0];
      out.push(
        h(
          "div",
          { class: "passes", role: "radiogroup", "aria-label": "Pass" },
          h("span", { class: "muted small" }, "In repeated bars, on pass"),
          ...passes.map((n) =>
            h(
              "button",
              { class: `kind${rv.pass === n ? " chosen" : ""}`, role: "radio", "aria-checked": String(rv.pass === n), "aria-label": `Pass ${n}`, onclick: () => ((rv.pass = n), renderPanel()) },
              String(n),
            ),
          ),
        ),
      );
    }
    if (rv.message) out.push(h("p", { class: "notice" }, rv.message));
  }
  if (rv.missed.length) {
    out.push(
      h(
        "ul",
        { class: "slips" },
        ...rv.missed.map((s, i) =>
          h(
            "li",
            {},
            describeSlip(s),
            h(
              "button",
              {
                class: "ghost remove",
                "aria-label": `Remove ${describeSlip(s)}`,
                onclick: () => {
                  rv.missed = rv.missed.filter((_, j) => j !== i);
                  void saveReview(p);
                },
              },
              "×",
            ),
          ),
        ),
      ),
    );
  }
  if (rv.picking) out.push(h("div", { class: "row" }, h("button", { class: "ghost", onclick: () => ((rv.picking = false), (rv.message = null), renderPanel()) }, "Done adding")));
  return out;
}

export function onSpot(spot: ScoreSpot) {
  const p = state.phase;
  if (p.kind !== "report" || !p.review?.picking || !state.view) return;
  const rv = p.review;
  const s = slipAt(state.view, spot, rv.slipKind, rv.pass);
  if (typeof s === "string") {
    rv.message = s;
    renderPanel();
    return;
  }
  rv.message = null;
  const next = addSlip(rv.missed, s);
  if (next === rv.missed) return renderPanel();
  rv.missed = next;
  void saveReview(p);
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
