import { tr } from './i18n.js';
import { dmod, esc, fmtDate, foldAttrs, mod, plink } from './presentation.js';

const githubSection = section => section?.state === 'ok' ? section : section?.last_success;
const githubState = item => item.state === 'merged' ? tr('Merged') : item.state === 'closed' ? tr('Closed') : item.draft ? tr('Draft') : tr('Open');
function githubSummary(p) {
  const g = p.facts?.github;
  if (!g || g.state === 'none') return '';
  const summary = ['pull_requests', 'issues'].map(kind => {
    const section = g[kind];
    const name = kind === 'issues' ? tr('Issues') : tr('Pull requests');
    return `<span class="github-count ${section?.state !== 'ok' ? 'muted' : ''}">${section?.state === 'ok' ? esc(section.total_open) : '?'} <span>${name}</span></span>`;
  }).join('');
  return `<span class="github-counts">${summary}</span>`;
}
function githubItem(item, kind) {
  const pr = kind === 'pull_requests';
  const review = { APPROVED: tr('Approved'), CHANGES_REQUESTED: tr('Changes requested'), REVIEW_REQUIRED: tr('Review required') }[item.review];
  const checks = { SUCCESS: tr('Checks passed'), FAILURE: tr('Checks failed'), ERROR: tr('Checks failed'), PENDING: tr('Checks pending'), EXPECTED: tr('Checks pending') }[item.checks];
  const state = githubState(item);
  const tone = item.state === 'merged' ? 'merged' : item.state === 'closed' ? 'closed' : item.draft ? 'draft' : 'open';
  return `<li class="github-item" data-search-anchor="github:${kind}:${esc(item.number)}" tabindex="-1">
    <div class="github-item-title"><span class="github-item-state ${tone}" title="${esc(state)}" aria-label="${esc(state)}">${pr ? '↗' : '○'}</span><button type="button" class="linkish" data-external="${esc(item.url)}">${esc(item.title)}</button><span class="faint">#${esc(item.number)}</span></div>
    <div class="github-item-meta"><span>${esc(state)}</span>${item.is_bug ? `<span class="tag bad">Bug</span>` : ''}${item.author ? `<span>${esc(item.author)}</span>` : ''}${review ? `<span>${esc(review)}</span>` : ''}${checks ? `<span class="${['FAILURE', 'ERROR'].includes(item.checks) ? 'bad-t' : ''}">${esc(checks)}</span>` : ''}<span>${tr('Updated {0}', fmtDate(item.updated_at))}</span></div>
    ${item.labels?.length ? `<div class="github-labels">${item.labels.map(label => `<span>${esc(label)}</span>`).join('')}${item.labels_complete === false ? `<span>…</span>` : ''}</div>` : ''}
  </li>`;
}
function githubList(p, kind) {
  const current = p.facts.github[kind], section = githubSection(current);
  const pr = kind === 'pull_requests', title = pr ? tr('Pull requests') : tr('Issues');
  const url = `${p.facts.github.url}/${pr ? 'pulls' : 'issues'}`;
  const stale = current?.state !== 'ok';
  const items = [...(section?.items || [])].sort((a, b) => String(b.updated_at).localeCompare(String(a.updated_at)));
  const open = items.filter(i => i.state === 'open'), closed = items.filter(i => i.state !== 'open');
  const list = entries => `<ul class="github-items">${entries.map(i => githubItem(i, kind)).join('')}</ul>`;
  const retained = section?.retained_items || [];
  const bugs = !pr ? open.filter(i => i.is_bug).length : 0;
  return `<div class="github-column"><div class="github-column-head"><h3>${title}</h3><span class="github-total">${!stale ? tr('{0} open', section.total_open) : tr('Unknown')}</span></div>
    ${stale ? `<p class="note">${tr('GitHub could not be refreshed. Check your connection and gh login.')}${section?.collected_at ? ` ${tr('Previous snapshot: {0}', fmtDate(section.collected_at))}` : ''}</p>` : `<p class="faint">${tr('Checked {0}', fmtDate(p.facts_collected_at))}${bugs ? ` · ${tr('{0} marked as bugs', bugs)}` : ''}</p>`}
    ${section ? `${open.length ? list(open.slice(0, 5)) : `<p class="github-empty">${pr ? tr('No open pull requests.') : tr('No open issues.')}</p>`}
    ${open.length > 5 ? `<details ${foldAttrs(`github:${p.id}:${kind}:more`)}><summary class="more">${tr('Show {0} more open items', open.length - 5)}</summary>${list(open.slice(5))}</details>` : ''}
    ${section.open_complete === false ? `<p class="note">${tr('Open list incomplete. Open GitHub for the complete list.')}</p>` : ''}
    ${closed.length ? `<details class="github-closed" ${foldAttrs(`github:${p.id}:${kind}:closed`)}><summary>${tr('Recently closed or merged ({0})', closed.length)}</summary>${list(closed)}${section.closed_complete === false ? `<p class="faint">${tr('Showing the 100 most recently updated closed items.')}</p>` : ''}</details>` : ''}` : ''}
    ${retained.length ? `<details class="github-closed" ${foldAttrs(`github:${p.id}:${kind}:retained`)}><summary>${tr('Previously observed items ({0})', retained.length)}</summary><p class="note">${tr('Current status was not observed for these items. Open GitHub to verify.')}</p>${list(retained)}</details>` : ''}
    <button type="button" class="linkish github-source" data-external="${esc(url)}">${tr('View on GitHub')} ↗</button></div>`;
}
function githubPanel(p) {
  const g = p.facts?.github;
  if (!g || g.state === 'none') return '';
  if (!g.repo) return `<div data-search-anchor="github" tabindex="-1">${dmod('GitHub', `<p class="muted">${tr('GitHub has not been checked. Refresh Facts to load pull requests and issues.')}</p>`)}</div>`;
  return `<div data-search-anchor="github" tabindex="-1">${dmod('GitHub', `<div class="github-grid">${githubList(p, 'pull_requests')}${githubList(p, 'issues')}</div>`, g.repo)}</div>`;
}
function githubOverview(projects) {
  const rows = projects.filter(p => p.facts?.github?.repo && (p.facts.github.state !== 'ok' || ['pull_requests', 'issues'].some(k => p.facts.github[k]?.total_open > 0)));
  return rows.length ? mod('github', 'GitHub', tr('Open contributions and reported issues across your Projects'), `<div class="github-projects">${rows.map(p => `<div class="github-project"><div>${plink(p.id)}<div class="faint">${esc(p.facts.github.repo)}</div></div>${githubSummary(p)}${p.github_unread ? `<span class="tag">${tr('Unread GitHub changes')}</span>` : ''}</div>`).join('')}</div>`) : '';
}

export { githubPanel, githubSummary, githubOverview };
