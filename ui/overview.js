import { tr, locale } from './i18n.js';
import { githubOverview, githubSummary } from './github.js';
import { S, call, errText, load, render, setPref, toast } from './app.js';
import { addDays, fbButtons, hiddenByRating, myNote, noteFor, noteForm, openQs, question, rated, react } from './feedback.js';
import { trackedTask } from './handoff.js';
import { ideaCard, newSinceVisit, newestIdeas, proposalCategory } from './ideas.js';
import { $, CI, STATUS, VERDICT, VERDICT_STATUS, ago, byId, byLastWork, bytes, days, daysSince, dmod, dot, esc, fmtDate, fmtShort, foldAttrs, lastWork, mod, num, openFolds, plink, streak, streakText, visible } from './presentation.js';
import { cardFreshness, goalLine, openDigestTarget, phasePill, projectUnread } from './projects.js';

let showAllRecent = false;

let warningFor = null;
const warningDrafts = {};

// ---------- facts-derived safety ----------
const acknowledged = (p, key) => !!(p.warnings || []).find(w => w.key === key && w.acknowledged);
function noRemoteTag(p) {
  return acknowledged(p, 'no_remote') ? `<span class="tag">${tr("intentionally without a remote")}</span>` : `<span class="tag">${tr("no remote configured")}</span>`;
}
function warningControls(p) {
  const warnings = p.warnings || [];
  if (!warnings.length) return '';
  const row = w => {
    const key = `${p.id}:${w.key}`;
    const control = w.can_acknowledge === false ? '' : w.acknowledged
      ? `<span>${esc(w.note)}</span><button class="linkish" type="button" data-warning-clear="${esc(w.key)}" data-project="${esc(p.id)}">${tr("warn again")}</button>`
      : warningFor === key ? `<div class="inrow"><input type="text" data-warning-note="${esc(key)}" aria-label="${tr("Why is this intentional?")}" maxlength="300" value="${esc(warningDrafts[key] || '')}" placeholder="${tr("e.g. intentionally local, no GitHub Project")}"><button class="btn" type="button" data-warning-save="${esc(w.key)}" data-project="${esc(p.id)}">${tr("Save")}</button><button class="linkish" type="button" data-warning-cancel>${tr("Cancel")}</button></div>`
        : `<button class="linkish" type="button" data-warning-open="${esc(w.key)}" data-project="${esc(p.id)}">${tr("Intentional")}</button>`;
    return `<div class="warning-row"><strong>${esc(w.key === 'ci_red' ? tr('CI failed\u0004warning') : tr(w.title || w.kind || w.key))}</strong>${control}</div>`;
  };
  const active = warnings.filter(w => !w.acknowledged), known = warnings.filter(w => w.acknowledged);
  return dmod(tr("Review warnings"), active.map(row).join('') + (known.length ? `<details class="acknowledged-warnings" ${foldAttrs(`acknowledged-warnings:${p.id}`)}><summary>${tr("{0} intentionally accepted", known.length)}</summary>${known.map(row).join('')}</details>` : ''), tr("Your reason applies to this finding. vWatch warns again if it changes materially."));
}
function safety(p) {
  const f = p.facts || {};
  const d = f.dirty || {};
  const out = { remote: f.has_remote, unsaved: null, level: '', ahead: Number.isFinite(f.ahead) ? f.ahead : null, ci: (f.ci || {}).state || 'unknown', leftovers: null };
  if (d.files) {
    // the saved observations know how long uncommitted work has existed; file times reset with every commit
    const run = streak(p, 'uncommitted');
    const age = run ? run.days : d.oldest_change ? daysSince(d.oldest_change) : 0;
    const since = run && run.days > 0 ? `, ${streakText(run)}` : age > 0 ? tr(", for {0}", days(age)) : '';
    const lines = d.line_counts?.ok === true && Number.isFinite(d.lines_added) && Number.isFinite(d.lines_removed)
      ? `+${num(d.lines_added)}/−${num(d.lines_removed)}` : tr("Line count unknown (measurement incomplete)");
    out.unsaved = tr("{0} files, {1}{2}", num(d.files), lines, since);
    out.unsavedShort = tr("{0} {1} uncommitted{2}", num(d.files), d.files === 1 ? tr("file") : tr("files"), age > 0 ? ` ${tr("· {0} d{1}", age, run && run.trend === 'growing' ? ' ↑' : '')}` : '');
  }
  const unpushed = streak(p, 'unpushed');
  out.aheadSince = unpushed && unpushed.days > 0 ? streakText(unpushed) : '';
  const ciRun = f.ci && f.ci.at && out.ci === 'red' ? daysSince(f.ci.at) : null;
  out.ciAge = ciRun != null && ciRun >= 2 ? tr("last Run {0} ago", days(ciRun)) : '';
  const unmerged = ((f.branches || {}).unmerged || []).length;
  const wts = (f.worktrees || {}).count || 0;
  const parts = [];
  if (unmerged) parts.push(tr("{0} unmerged {1}", unmerged, unmerged === 1 ? 'Branch' : 'Branches'));
  if (wts) parts.push(`${wts} ${wts === 1 ? 'Worktree' : 'Worktrees'}${(f.worktrees || {}).prunable ? tr(", {0} stale", (f.worktrees || {}).prunable) : ''}`);
  out.leftovers = parts.join(' · ') || null;
  return out;
}


function renderRunStatus() {
  const r = S.run_status;
  const control = $('#report-status');
  control.hidden = !r;
  if (!r) return;
  const labels = { unknown: tr("Reports not checked yet"), running: tr("Checking reports"), stalled: tr("Review incomplete"), incomplete: tr("Review incomplete"), failed: tr("Review failed"), complete: tr("Reports checked") };
  const latest = r.latest || {}, counts = latest.counts || {};
  const pending = Array.isArray(r.pending_owner_replies) ? r.pending_owner_replies.length : Number(r.pending_owner_replies || 0);
  const reasonText = value => {
    if (Array.isArray(value)) return value.map(reasonText).join(', ');
    if (value && typeof value === 'object') return reasonText(value.message || value.code);
    const labels = { no_card: tr("Assessment missing"), changed: tr("Project changed"), ci_changed: tr("CI changed"), github_changed: tr("GitHub changed"), answered: tr("Your answer is not in the report yet"), status_changed: tr("Your instructions changed"), new_fields: tr("Assessment needs additional fields"), stale: tr("Assessment is outdated"), idea_review: tr("Ideas are being reconsidered"), missing: tr("Portfolio brief missing"), new_day: tr("Today's portfolio brief missing"), owner_idea: tr("Your new idea needs assessment"), cards_changed: tr("Project reports updated"), cards_will_change: tr("Pending Project reports need updating first"), facts_unreadable: tr("Facts could not be read"), facts_missing: tr("Facts missing"), path_missing: tr("Project folder missing"), not_a_git_repository: tr("Not a Git repository"), git_status_failed: tr("Git status could not be read"), agent_failed: tr("Agent could not complete the review"), project_removed: tr("Project no longer watched"), project_archived: tr("Project archived") };
    return labels[value] || (typeof value === 'string' && !/^[a-z]+(?:_[a-z]+)+$/.test(value) ? value : tr("Further review needed"));
  };
  const name = p => byId(p.id) ? plink(p.id) : esc(p.name || p.id);
  const projects = latest.projects || [];
  const completed = p => ['current', 'complete', 'completed', 'written'].includes(p.status);
  const excluded = p => ['project_removed', 'project_archived'].includes(p.reason) || p.status === 'skipped';
  const checked = projects.filter(p => completed(p) && !excluded(p));
  const versionChange = p => {
    const version = p.card_version ?? p.version;
    return Number.isInteger(p.initial_version) && Number.isInteger(version) && version >= p.initial_version && version > 0 ? version - p.initial_version : null;
  };
  const updated = checked.filter(p => versionChange(p) > 0);
  const unchanged = checked.filter(p => versionChange(p) === 0);
  const unspecified = checked.filter(p => versionChange(p) == null);
  const group = (title, list) => list.length ? `<p><b>${title} (${list.length}):</b> ${list.map(name).join(', ')}.</p>` : '';
  const outcomes = group(tr("Reports updated"), updated) + group(tr("Retained unchanged"), unchanged)
    + (unspecified.length ? `${group(tr("Reports checked"), unspecified)}<p class="faint">${tr("Whether these reports were revised was not recorded.")}</p>` : '')
    + (!checked.length && counts.current ? `<p>${tr("{0} of {1} Project reports were current. Individual updates were not recorded.", counts.current, counts.total || counts.current)}</p>` : '');
  const problems = projects.filter(p => !completed(p) && !excluded(p));
  const lines = problems.map(p => `<li>${name(p)}: ${esc(({ pending: tr("pending"), failed: tr("failed"), changed: tr("changed again"), running: tr("in progress") })[p.status] || tr("still open"))}${p.error || p.reason ? ` · ${esc(reasonText(p.error || p.reason))}` : ''}</li>`).join('');
  const repair = typeof r.repair_task === 'string' ? r.repair_task : r.repair_task && (r.repair_task.prompt || r.repair_task.text);
  const pf = latest.portfolio;
  const portfolioText = !pf ? '' : completed(pf)
    ? versionChange(pf) > 0 || pf.status === 'written' ? tr("Portfolio brief rewritten. It brings together priorities, connections and ideas.")
      : versionChange(pf) === 0 ? tr("Portfolio brief reviewed and retained unchanged.")
        : tr("Portfolio brief reviewed. Whether it was revised was not recorded.")
    : tr("Portfolio brief {0}{1}", pf.status === 'failed' ? tr("could not be updated") : tr("pending"), pf.error || pf.reason ? `: ${reasonText(pf.error || pf.reason)}` : '.');
  const timestamp = value => {
    const date = new Date(value);
    return value && Number.isFinite(date.getTime()) ? tr("{0}", date.toLocaleString(locale(), { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' })) : null;
  };
  const finished = timestamp(r.last_successful && r.last_successful.finished_at || (r.state === 'complete' && latest.finished_at));
  const started = timestamp(latest.started_at);
  const timing = finished ? tr("Last complete review: {0}.", finished) : r.state === 'complete' ? tr("Review complete; completion time not recorded.") : tr("No complete review recorded yet.");
  // The summary counts replies awaiting incorporation; name the Projects that hold them.
  const pendingProjects = pending ? visible().filter(p => p.pending_owner_replies > 0) : [];
  // Keep the native details element itself in place so refresh preserves open state and summary focus.
  control.setAttribute('data-state', pending && r.state === 'complete' ? 'incomplete' : r.state || 'unknown');
  $('#report-status-summary').textContent = `${labels[r.state] || labels.unknown}${pending ? ` · ${pending} ${pending === 1 ? tr("answer pending") : tr("answers pending")}` : ''}`;
  $('#report-status-body').innerHTML = `<p class="faint">${esc(timing)}</p>${r.state !== 'complete' && started ? `<p>${tr("Current review started: {0}.", esc(started))}</p>` : ''}${outcomes}${portfolioText ? `<p>${esc(portfolioText)}</p>` : ''}${lines ? `<ul class="report-status-problems">${lines}</ul>` : ''}${pending ? `<p>${tr("{0} {1} to be incorporated into the Project reports.", pending, pending === 1 ? tr("answer is waiting") : tr("answers are waiting"))}${pendingProjects.length ? ` ${tr("Pending in: {0}.", pendingProjects.map(p => plink(p.id)).join(', '))}` : ''}</p>` : ''}${r.state === 'unknown' ? `<p>${tr("An Agent reviews Projects and writes reports as needed. “Measure Git facts” does not update Agent reports.")}</p>` : ''}${repair ? `<button class="btn" type="button" data-copy="${esc(repair)}">${tr("Copy Task to resume")}</button>` : ''}`;
}

// what the facts say about a project, as a few short badges

const plural = (n, one, many) => `${num(n)} ${n === 1 ? one : many}`;
// two lines of work that change the same files may conflict when merged
const lineName = l => l.kind === 'main' ? tr("local changes in the main folder") : l.kind === 'worktree' ? `Worktree ${l.name}` : `Branch ${l.name}`;
const collisions = p => (p.facts && p.facts.collisions) || [];
const collisionText = c => tr("{0} and {1} change {2}: {3}{4}", lineName(c.a), lineName(c.b), plural(c.count, tr("the same file"), tr("the same files")), c.files.join(', '), c.count > c.files.length ? ' …' : '');
function collisionTag(p) {
  const list = collisions(p);
  return list.length ? `<span class="tag warn" title="${esc(list.map(collisionText).join('\n'))}">${list.length === 1 ? tr("Overlap") : tr("{0} overlaps", list.length)}</span>` : '';
}
const bareVersion = v => String(v || '').trim().replace(/^v/i, '');
// the newest tag, the work since, and whether the installed copy is older
function releaseText(p) {
  const r = p.facts && p.facts.release;
  if (!r) return null;
  const installed = p.card && p.card.handbook && p.card.handbook.installed;
  const inst = installed && installed.version && bareVersion(installed.version) !== bareVersion(r.tag) ? ` ${tr("· installed: {0}", installed.version)}` : '';
  return `${r.tag}${r.date ? ` ${tr("from {0}", fmtDate(r.date))}` : ''} · ${r.commits_since ? tr("{0} since then", plural(r.commits_since, 'Commit', 'Commits')) : tr("none since then")}${inst}`;
}

function signals(p) {
  const f = p.facts || {};
  if (!f.is_git) return `<span class="tag">${f.error === 'path_missing' ? tr("Folder missing") : tr("not Git")}</span>`;
  const s = safety(p);
  const out = [];
  if (s.remote === false) out.push(noRemoteTag(p));
  if (s.unsavedShort) out.push(`<span class="tag ${s.level}">${esc(s.unsavedShort)}</span>`);
  if (s.ahead > 0) out.push(`<span class="tag"${s.aheadSince ? ` title="${esc(s.aheadSince)}"` : ''}>${tr("{0} local commits ahead of upstream", s.ahead)}</span>`);
  if (s.ahead == null) out.push(`<span class="tag">${tr("Push state unknown")}</span>`);
  if (s.ci === 'red') out.push(`<span class="tag bad"${s.ciAge ? ` title="${esc(s.ciAge)}"` : ''}>${tr("CI failed")}</span>`);
  if (!s.unsaved && f.dirty && f.dirty.files === 0) out.push(`<span class="tag">${tr("Working tree clean")}</span>`);
  out.push(collisionTag(p));
  return out.join('');
}
// Rank owner action above routine repository activity. Counts of dirty files,
// local commits and worktrees are facts, not a measure of urgency.
const projectTasks = p => (S.tasks || []).filter(t => (t.projects || []).includes(p.id));
const goalIsDue = p => !!(p.goal && p.goal_due && p.goal_due <= S.today && p.status !== 'done');
const risk = p => (projectTasks(p).some(t => t.status === 'blocked') ? 100 : 0)
  + (projectTasks(p).some(t => t.status === 'review') ? 80 : 0)
  + (goalIsDue(p) ? 60 : 0)
  + (p.card ? Math.min(openQs(p.card).length, 2) * 20 : 0)
  + (safety(p).ci === 'red' ? 8 : 0)
  + (collisions(p).length && !acknowledged(p, 'worktrees') ? 5 : 0)
  + (projectUnread(p) ? 2 : 0);
const byAttention = list => [...list].sort((a, b) => risk(b) - risk(a) || (lastWork(b) || '').localeCompare(lastWork(a) || '') || a.name.localeCompare(b.name));

function blockProjects() {
  const list = byAttention(visible());
  if (!list.length) return '';
  const tile = p => {
    const c = p.card, waiting = c ? openQs(c).length : 0;
    const fresh = projectUnread(p) ? `<span class="pill new">${tr("unread")}</span>` : '';
    const tasks = projectTasks(p), blocked = tasks.filter(t => t.status === 'blocked').length, review = tasks.filter(t => t.status === 'review').length;
    return `<button class="tile" type="button" data-open="${esc(p.id)}">
      <div class="h"><span class="name">${dot(p.id)}${esc(p.name)}</span><span class="pills">${fresh}${p.status !== 'active' ? `<span class="pill unknown">${esc(STATUS[p.status])}</span>` : phasePill(p)}</span></div>
      <p class="voice">${c ? `„${esc(c.personality || c.headline)}“` : `<span class="faint">${tr("No assessment yet. The next Agent Run will write it.")}</span>`}</p>
      ${c && c.personality ? `<p class="project-headline">${esc(c.headline)}</p>` : ''}
      ${goalLine(p)}
      <div class="badges">${githubSummary(p)}${blocked ? `<span class="tag ask">${tr("{0} blocked", blocked)}</span>` : ''}${review ? `<span class="tag ask">${tr("{0} for review", review)}</span>` : ''}${waiting ? `<span class="tag ask">${waiting} ${waiting === 1 ? tr("Decision") : tr("Decisions")}</span>` : ''}${safety(p).ci === 'red' ? `<span class="tag bad">${tr("CI failed")}</span>` : ''}</div>
      <div class="tfoot">${cardFreshness(p)}</div>
    </button>`;
  };
  return mod('projects', tr("Your Projects"), tr("Decisions, pending results and due goals first"), `<div class="tiles">${list.map(tile).join('')}</div>`);
}

function blockRecent(limit = 10) {
  const items = visible().flatMap(p => (p.card ? p.card.recent_changes : []).map((c, index) => ({ ...c, project: p.id, reportedAt: p.card_updated_at || '', unread: (p.unread_recent_changes || []).includes(index) }))).filter(c => daysSince(c.date) <= 14).sort((a, b) => b.date.localeCompare(a.date) || b.reportedAt.localeCompare(a.reportedAt));
  if (!items.length) return '';
  const shownItems = showAllRecent ? items : items.slice(0, limit);
  let last = '';
  const body = shownItems.map(c => {
    const h = c.date !== last ? `<div class="day-h">${fmtShort(c.date)} · ${ago(c.date)}</div>` : '';
    last = c.date;
    const fresh = c.unread ? ` <span class="pill new">${tr("unread")}</span>` : '';
    const p = byId(c.project);
    const head = `<span class="t">${esc(c.title)}${fresh}</span><span class="pmark">${dot(c.project)}${esc(p ? p.name : c.project)}</span>`;
    return `${h}${c.detail ? `<details class="ev-item" ${foldAttrs(`recent:${c.project}:${c.date}:${c.title}:${c.detail}`)}><summary>${head}</summary><p>${esc(c.detail)}</p></details>` : `<div class="ev-item"><div class="sum">${head}</div></div>`}`;
  }).join('');
  const more = items.length > limit ? `<div class="recent-controls"><span class="faint">${showAllRecent ? tr("{0} entries", items.length) : tr("{0} newest of {1}", limit, items.length)}</span><button class="more" type="button" data-recent-all>${showAllRecent ? tr("show only the newest {0}", limit) : tr("show all {0}", items.length)}</button></div>` : '';
  return mod('recent', tr("What happened"), tr("Last 14 days, newest first. On the same day, recently updated Cards come first. Click for details"), `${more}<div class="events">${body}</div>`);
}

function blockSafety() {
  const rows = byLastWork(visible()).filter(p => p.facts && p.facts.is_git).map(p => {
    const s = safety(p);
    const unsaved = [s.unsaved ? `<span>${esc(s.unsaved)}</span>` : p.facts.dirty && p.facts.dirty.files === 0 ? tr("Working tree clean") : tr("Working tree state unknown"), s.ahead == null ? tr("Push state unknown") : s.ahead > 0 ? tr("{0} local commits ahead of upstream{1}", s.ahead, s.aheadSince ? `, ${esc(s.aheadSince)}` : '') : tr("No commits ahead of the local upstream state")].join('<br>');
    const ci = CI[s.ci] || CI.unknown;
    return `<tr><td>${plink(p.id)}</td>
      <td>${s.remote ? `<span class="tag">${esc((p.facts.remotes || []).map(r => r.name).join(', ') || tr("Remote configured"))}</span>` : s.remote === false ? noRemoteTag(p) : `<span class="faint">${tr("unknown")}</span>`}</td>
      <td>${unsaved}</td>
      <td>${s.leftovers ? `<span class="faint">${esc(s.leftovers)}</span>` : ''} ${collisionTag(p)}</td>
      <td>${ci[1] ? `<span class="tag ${ci[1]}">${ci[0]}</span>` : `<span class="faint">${ci[0]}</span>`}${s.ciAge ? `<div class="faint">${esc(s.ciAge)}</div>` : ''}</td></tr>`;
  }).join('');
  if (!rows) return '';
  return mod('safety', tr("Git state"), tr("Locally measured facts. A remote does not prove a backup; upstream state is read without fetching."), `<div class="tablewrap"><table class="safety"><thead><tr><th>${tr("Project")}</th><th>Remote</th><th>${tr("Working tree")}</th><th>${tr("Other lines of work")}</th><th>CI</th></tr></thead><tbody>${rows}</tbody></table></div>`);
}

// what the agents did overnight, with the signs that something went wrong
function blockNight() {
  const rows = byLastWork(visible()).filter(p => p.facts && p.facts.night && (p.facts.night.commits || p.facts.night.uncommitted_touched)).map(p => {
    const n = p.facts.night;
    const warn = [n.reverts ? `<span class="tag warn">${plural(n.reverts, 'Revert', 'Reverts')}</span>` : '', (p.facts.ci || {}).state === 'red' ? `<span class="tag bad">${tr("CI failed")}</span>` : '', collisionTag(p)].join('');
    const what = [n.commits ? tr("{0}, +{1}/−{2} lines", plural(n.commits, 'Commit', 'Commits'), num(n.lines_added), num(n.lines_removed)) : '', n.uncommitted_touched ? tr("{0} edited without a commit", plural(n.uncommitted_touched, tr("file"), tr("files"))) : ''].filter(Boolean).join(' · ');
    return `<div class="row"><div class="t">${plink(p.id)}</div><div class="badges">${warn}</div><div class="d">${what}</div></div>`;
  }).join('');
  return mod('night', tr("Since yesterday evening"), rows ? tr("What happened since 18:00 yesterday, across all branches and worktrees") : null, rows ? `<div class="list">${rows}</div>` : `<p class="faint">${tr("Quiet since 18:00 yesterday.")}</p>`);
}

// build output and installed packages that can be recreated; freeing them is safe, most of all in resting projects
function blockSpace() {
  const list = visible().filter(p => p.facts?.space?.ok !== true || p.facts.space.total_bytes >= 1e8).sort((a, b) => (b.facts?.space?.total_bytes || 0) - (a.facts?.space?.total_bytes || 0));
  const complete = list.every(p => p.facts?.space?.ok === true && Number.isFinite(p.facts.space.total_bytes));
  const total = complete ? list.reduce((a, p) => a + p.facts.space.total_bytes, 0) : null;
  if (complete && total < 1e9) return '';
  const rows = list.map(p => {
    const sp = p.facts?.space || {}, phase = p.card && p.card.phase;
    const resting = phase === 'dormant' || phase === 'done' || p.status === 'parked' || p.status === 'done';
    const dirs = (sp.dirs || []).filter(d => d.ok !== true || d.bytes >= 1e6).slice(0, 4).map(d => `<button class="linkish mono" type="button" data-external="${esc(p.path + '\\' + d.path.replace(/\//g, '\\'))}" title="${tr("Open in Explorer")}">${esc(d.path)}</button> ${d.ok === true && Number.isFinite(d.bytes) ? bytes(d.bytes) : tr("Size unknown")}`).join(' · ');
    return `<div class="row${resting ? ' resting' : ''}"><div class="t">${plink(p.id)}${resting ? ` <span class="tag good">${tr("resting")}</span>` : ''}</div><div class="mono">${sp.ok === true && Number.isFinite(sp.total_bytes) ? bytes(sp.total_bytes) : tr("Size unknown")}</div><div class="d">${dirs}</div></div>`;
  }).join('');
  return mod('space', tr("Disk space"), complete ? tr("{0} in reproducible build and package folders. Measured once a day", bytes(total)) : tr("Total size unknown: not all folders could be fully measured."), `<div class="list">${rows}</div>`);
}

// patterns, synergies and verdicts: what shows only when all projects lie side by side
function blockAcross() {
  const pf = S.portfolio || {};
  const verdict = r => {
    const v = VERDICT[r.verdict] || [r.verdict, ''];
    const name = byId(r.project) ? byId(r.project).name : r.project;
    if (noteFor === r.id) return noteForm(r.id, `${v[0]}: ${name}`);
    if (hiddenByRating(r.id)) return '';
    const p = byId(r.project), target = VERDICT_STATUS[r.verdict];
    const adopt = p && target && p.status !== target ? `<div class="taskrow"><span class="task-actions"><button class="linkish task" type="button" data-verdict-status="${esc(target)}" data-project="${esc(p.id)}" title="${tr("Sets your intent for the Project; Agents follow it")}">${tr("Apply “{0}”", esc(STATUS[target]))}</button></span></div>` : '';
    return `<div class="idea"><div class="kind">${tr("Park or revive?")}</div><div class="h"><div class="t">${esc(name)}</div><span class="tag ${v[1]}">${esc(v[0])}</span></div>
      <div class="why">${esc(r.why)}</div>${myNote(r.id)}<div class="foot"><div class="who">${plink(r.project)}</div>${fbButtons(r.id)}</div>${adopt}</div>`;
  };
  const cards = [
    ...(pf.synergies || []).map(s => ideaCard(s, s.projects, null, tr("Connection"))),
    ...(pf.park_or_revive || []).map(verdict),
  ].filter(Boolean);
  return cards.length ? mod('across', tr("Across all Projects"), tr("What becomes visible when you look at them together"), `<div class="cards3">${cards.join('')}</div>`) : '';
}


function blockWeek() {
  const r = (S.portfolio || {}).week_review;
  if (!r || r.week !== S.review_week) return '';
  const list = xs => (xs || []).length ? `<ul class="bullets">${xs.map(x => `<li>${esc(x)}</li>`).join('')}</ul>` : `<p class="faint">${tr("nothing")}</p>`;
  return mod('week', tr("Week {0} review", Number(r.week.split('-W')[1])), r.time_note || null, `<div class="weekgrid"><div><h3>${tr("Completed")}</h3>${list(r.done)}</div><div><h3>${tr("Left unfinished")}</h3>${list(r.stalled)}</div></div>`);
}

function missingCardsNote() {
  const missing = visible().filter(p => !p.card);
  if (!missing.length) return '';
  return `<div class="note" style="margin-top:24px">${tr("{0} no assessment yet: {1}. The next Agent Run writes it.", missing.length === 1 ? tr("One Project has") : tr("{0} Projects have", missing.length), missing.map(p => plink(p.id)).join(', '))} <button class="linkish" type="button" data-open-settings>${tr("How do I set up the Run?")}</button></div>`;
}

// ---------- Discover: what is new since the owner's previous session ----------
let inspectedTask = null;
const ratedInFeed = new Set(); // proposals rated here stay visible in place until the next state
const visitStamp = at => new Date(at).toLocaleString(locale(), { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' });

// Current proposals worth discovering; upkeep suggestions stay with the Projects.
function feedProposals() {
  return (S.proposals || []).filter(p => p.in_report && p.item && !(p.kind === 'suggestion' && p.item.type === 'cleanup'))
    .map(p => ({ ...p, id: p.item.id || p.id, project: p.scope === '@portfolio' ? null : p.scope, firstSeen: p.first_seen }))
    .filter(p => p.id && (!p.project || visible().some(v => v.id === p.project)));
}
const isIdea = p => proposalCategory(p.item, p.kind) === 'idea';
function proposalCard(p) {
  const s = p.item, current = rated(p.id);
  const source = p.kind === 'new_app' ? tr("New app") : p.kind === 'synergy' ? tr("Connection") : '';
  const projects = p.project ? [p.project] : (s.projects || []).filter(byId);
  const rate = [['up', tr("good")], ['later', tr("later")], ['down', tr("reject")]].map(([v, label]) => `<button type="button" data-feed-rate="${v}" data-feed-item="${esc(p.id)}" aria-pressed="${current === v}">${label}</button>`).join('');
  return `<article class="feed-card${current ? ' rated' : ''}"><div class="feed-source"><span class="tag">${isIdea(p) ? tr("Idea") : tr("Recommendation")}</span>${source ? `<span class="kind">${esc(source)}</span>` : ''}${projects.map(plink).join('')}</div>
    <h3>${esc(s.title)}</h3>${s.why || s.pitch ? `<p class="why">${esc(s.why || s.pitch)}</p>` : ''}${s.because ? `<p class="why"><b>${tr("Because:")}</b> ${esc(s.because)}</p>` : ''}
    <div class="feed-rate" role="group" aria-label="${tr("Rate this proposal")}">${rate}</div></article>`;
}
function feedNew() {
  const all = feedProposals();
  const fresh = newestIdeas(all.filter(p => newSinceVisit(p.first_seen))).sort((a, b) => Number(!isIdea(a)) - Number(!isIdea(b)));
  if (fresh.length) return `<section class="feed-section feed-new"><h2 class="feed-h">${tr("New since your last visit")} <span class="count">${fresh.length}</span></h2><div class="feed-cards">${fresh.map(proposalCard).join('')}</div></section>`;
  const latest = newestIdeas(all.filter(p => isIdea(p) && (S.feedback[p.id]?.value !== 'down' || ratedInFeed.has(p.id)))).slice(0, 3);
  // Before the first recorded visit nothing counts as new; the section explains itself.
  if (!(S.changes && S.changes.has_baseline)) return `<section class="feed-section feed-new"><h2 class="feed-h">${tr("New since your last visit")}</h2><p class="feed-quiet">${tr("From your next visit on, new proposals appear here.")}</p>${latest.length ? `<h3 class="feed-sub">${tr("Latest")}</h3><div class="feed-cards">${latest.map(proposalCard).join('')}</div>` : ''}</section>`;
  // Nothing new: no "new" framing, just the newest ideas under a calm header.
  return latest.length ? `<section class="feed-section feed-new"><h2 class="feed-h">${tr("Latest")}</h2><div class="feed-cards">${latest.map(proposalCard).join('')}</div></section>` : '';
}
// The same rating call as the Ideas tab, in one click: "later" uses the default snooze.
async function rateFromFeed(id, v) {
  const value = rated(id) === v ? null : v;
  const until = value === 'later' ? addDays(S.today, S.snooze_days || 7) : undefined;
  const msg = value === 'down' ? tr("Saved under “Rejected”. Agents will not propose this again.")
    : value === 'up' ? tr("Saved under “Liked”. No Task assigned yet.")
      : value === 'later' ? tr("Back on {0}.", fmtDate(until)) : null;
  ratedInFeed.add(id);
  await react(id, value, undefined, msg, until);
}

function taskInspection() {
  const selected = inspectedTask && (S.tasks || []).find(t => t.id === inspectedTask);
  return selected ? `<div class="task-inspection"><button type="button" class="linkish" data-task-inspection-close>${tr("Close Task view")}</button>${trackedTask(selected, true)}</div>` : '';
}
// Blocked Tasks, results to confirm and the open decisions wait first; the
// questions themselves stay with their Project's voice.
function feedWaiting() {
  const tasks = (S.tasks || []).filter(t => ['blocked', 'review'].includes(t.status)).sort((a, b) => Number(a.status !== 'blocked') - Number(b.status !== 'blocked'));
  // The single most important blocked Task stays visible without expanding; the
  // fold key stays stable and an explicit fold choice still wins over the default.
  const primary = tasks[0] && tasks[0].status === 'blocked' ? tasks[0] : null;
  const openAttrs = t => { const key = `attention:${t.id}`; return foldAttrs(key) + (!openFolds.has(key) && t === primary ? ' open' : ''); };
  const row = t => `<details class="attention-row" ${openAttrs(t)}><summary><span class="tag ask">${t.status === 'blocked' ? tr("Blocked") : tr("Review result")}</span><span class="attention-title">${esc(t.title)}</span><span class="faint">#${t.id}</span></summary><div class="attention-detail">${trackedTask(t)}</div></details>`;
  const questions = visible().reduce((n, p) => n + (p.card ? openQs(p.card).length : 0), 0);
  const decisions = questions ? `<div class="attention-row attention-decisions"><span class="tag ask">${questions === 1 ? tr("Decision") : tr("Decisions")}</span><span class="attention-title">${questions} ${questions === 1 ? tr("Decision") : tr("Decisions")}</span><button class="linkish" type="button" data-round-start>${questions === 1 ? tr("Answer now") : tr("{0} decisions in sequence", questions)}</button></div>` : '';
  return (tasks.length || decisions ? `<section class="feed-section feed-waiting"><h2 class="feed-h">${tr("Waiting for you")}</h2><div class="attention-list">${tasks.map(row).join('')}${decisions}</div></section>` : '') + taskInspection();
}

const digestTitle = e => e.title_prefix ? `${tr(e.title_prefix)}: ${e.source_title}` : e.title;
const digestRow = e => `<div class="change-item"><div class="h"><span class="change-kind">${esc(({ new: tr("New"), resolved: tr("No longer open"), decision_applied: tr("Answer incorporated") })[e.kind] || e.kind)}</span></div><div class="t">${e.project && e.target ? `<button type="button" class="linkish" data-digest-project="${esc(e.project)}" data-digest-target="${esc(JSON.stringify(e.target))}" title="${tr("Open in Project")}">${esc(digestTitle(e))}</button>` : esc(digestTitle(e))}</div>${e.detail ? `<div class="why">${esc(e.generated_detail ? tr(e.detail) : e.detail)}</div>` : ''}${e.next_step ? `<div class="why"><b>${tr("Next step:")}</b> ${esc(tr(e.next_step))}</div>` : ''}</div>`;
// One card per Project with something to say: unread report content, digest entries or open questions.
function feedVoices() {
  const entries = (S.changes && S.changes.entries) || [];
  const voices = visible().map(p => {
    const news = entries.filter(e => e.project === p.id), open = p.card ? openQs(p.card).length : 0;
    return { p, news, open, score: news.length + open + (projectUnread(p) ? 1 : 0) };
  }).filter(v => v.score > 0)
    .sort((a, b) => b.score - a.score || (lastWork(b.p) || '').localeCompare(lastWork(a.p) || '') || a.p.name.localeCompare(b.p.name));
  if (!voices.length) return '';
  const card = ({ p, news }) => {
    const c = p.card, asked = c ? c.waiting_on_you.filter(w => rated(w.id) !== 'later') : [];
    return `<article class="voice-card"><div class="voice-head">${plink(p.id)}${projectUnread(p) ? `<span class="pill new">${tr("unread")}</span>` : ''}</div>
      ${c && c.headline ? `<p class="voice-headline">${esc(c.headline)}</p>` : ''}${c && c.personality ? `<p class="voice-line">„${esc(c.personality)}“</p>` : ''}
      ${news.length ? `<div class="digest-items">${news.map(digestRow).join('')}</div>` : ''}${asked.length ? `<ul class="qs">${asked.map(w => question(w)).join('')}</ul>` : ''}</article>`;
  };
  // The decision round starts from "Waiting for you", before the ideas.
  return `<section class="feed-section feed-voices"><h2 class="feed-h">${tr("Project voices")}</h2><div class="voice-cards">${voices.map(card).join('')}</div></section>`;
}

const unreleased = p => (p.facts?.release?.commits_since || 0) >= 10;
// Upkeep across Projects in one quiet line; the Projects tab holds the details.
function feedRoutine() {
  const git = visible().filter(p => p.facts && p.facts.is_git);
  const groups = [
    [visible().filter(p => p.facts?.error === 'path_missing'), n => tr("{0} with a missing folder", n), () => ''],
    [git.filter(p => safety(p).ci === 'red'), n => tr("CI failed in {0}", n), p => safety(p).ciAge],
    [git.filter(p => safety(p).ahead > 0), n => tr("{0} with unpushed commits", n), p => tr("{0} local commits ahead of upstream", safety(p).ahead)],
    [git.filter(p => safety(p).unsaved), n => tr("{0} with uncommitted changes", n), p => safety(p).unsaved],
    [git.filter(unreleased), n => tr("{0} with commits since the last release", n), p => releaseText(p)],
  ].filter(([list]) => list.length);
  if (!groups.length) return '';
  const count = list => `${num(list.length)} ${list.length === 1 ? tr("Project") : tr("Projects")}`;
  const part = ([list, text, detail]) => `<span title="${esc(list.map(p => [p.name, detail(p)].filter(Boolean).join(': ')).join('\n'))}">${esc(text(count(list)))}</span>`;
  return `<p class="feed-routine"><span class="feed-routine-label">${tr("Routine")}</span><span class="feed-routine-items">${groups.map(part).join(' · ')}</span><button class="linkish" type="button" data-nav="board">${tr("Go to Projects")}</button></p>`;
}

async function openTaskResult(id) {
  if (!(S.tasks || []).some(t => t.id === id)) return;
  inspectedTask = id;
  await setPref('style', 'handover');
  render();
  const el = document.querySelector(`.task-inspection [data-search-anchor="task:${id}"]`);
  if (el) { el.classList?.add('search-hit'); el.scrollIntoView?.({ block: 'center' }); el.focus({ preventScroll: true }); }
}
function renderHandover() {
  const c = S.changes || {}, greeting = S.portfolio && S.portfolio.greeting;
  const since = c.has_baseline && Number.isFinite(Date.parse(c.since)) ? tr("Since your last visit · {0}", visitStamp(c.since)) : '';
  const head = greeting || since ? `<div class="greet">${since ? `<div class="kicker">${esc(since)}</div>` : ''}${greeting ? `<h2>${esc(greeting)}</h2>` : ''}</div>` : '';
  return `<div class="handover feed">${head}${feedWaiting()}${feedNew()}${feedVoices()}${githubOverview(visible())}${feedRoutine()}${missingCardsNote()}</div>`;
}


async function saveWarning(project, key, clear = false) {
  const draftKey = `${project}:${key}`, note = clear ? null : (warningDrafts[draftKey] || '').trim();
  if (!clear && !note) { toast(tr("Briefly explain why this is intentional.")); return; }
  try {
    await call('set_warning_ack', { project, key, note });
    warningFor = null; delete warningDrafts[draftKey]; await load(false);
    toast(clear ? tr("This finding is shown as a warning again.") : tr("Saved as an intentional decision. Changed findings will be reported again."));
  } catch (e) { toast(`${tr("Not saved:")} ` + errText(e)); }
}
function handleOverviewClick(e, t) {
  const rate = t.closest('[data-feed-rate]');
  if (rate) { rateFromFeed(rate.dataset.feedItem, rate.dataset.feedRate); return true; }
  if (t.closest('[data-task-inspection-close]')) { inspectedTask = null; render(); return true; }
  const digest = t.closest('[data-digest-project]');
  if (digest) { openDigestTarget(digest.dataset.digestProject, JSON.parse(digest.dataset.digestTarget)); return true; }
  const warningOpen = t.closest('[data-warning-open]');
  if (warningOpen) { warningFor = `${warningOpen.dataset.project}:${warningOpen.dataset.warningOpen}`; render(); return true; }
  const warningSave = t.closest('[data-warning-save]');
  if (warningSave) { saveWarning(warningSave.dataset.project, warningSave.dataset.warningSave); return true; }
  const warningClear = t.closest('[data-warning-clear]');
  if (warningClear) { saveWarning(warningClear.dataset.project, warningClear.dataset.warningClear, true); return true; }
  if (t.closest('[data-warning-cancel]')) { warningFor = null; render(); return true; }
  if (t.closest('[data-recent-all]')) { showAllRecent = !showAllRecent; render(); return true; }
  return false;
}

function handleWarningInput(e) {
  if (e.target.dataset && e.target.dataset.warningNote) warningDrafts[e.target.dataset.warningNote] = e.target.value;
  return false;
}

export { blockAcross, blockNight, blockProjects, blockRecent, blockSafety, blockSpace, blockWeek, byAttention, collisionText, collisions, feedWaiting, handleOverviewClick, handleWarningInput, noRemoteTag, openTaskResult, plural, projectTasks, releaseText, renderHandover, renderRunStatus, risk, safety, warningControls };
