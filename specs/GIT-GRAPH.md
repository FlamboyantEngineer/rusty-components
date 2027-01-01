# Git graph

Reference: ui-components `specs/GIT-GRAPH.md`, `labs/reference/git-graph.css`. A commit history
after the source control graph of a code editor. Not ported: the branch menu's filter above ten
branches (the menu has no filter field), and the visually hidden ref names (in egui a row's button
names its refs itself).

## RC-GIT-GRAPH-1 Graph

- **1.1** `order_git_commits` orders commits given in any order so that each comes before its
  parents, newest first among those that may come next, as `git log --date-order` does. Equal
  dates keep the order in which the commits became eligible. A repeated hash keeps its first
  entry and a repeated parent gets one line. `layout_git_graph` lays them out in lanes counted from
  0 at the start edge: a commit takes the leftmost lane waiting for it, or the first free one;
  every other lane waiting for it ends in its node; its first parent continues its lane, and each
  other parent joins the lane already waiting for it or opens a new lane after the commit's, with
  the next color slot. Every line and node keeps its lane's slot, wrapped at `color_count` (10 by
  default). `GitGraph` orders and lays out the commits it is given itself (UIC-GIT-GRAPH-1.1).
- **1.2** `GitGraph` draws a list named by its label with a 22 px row per commit: the cell, as
  a code editor's graph draws it, in lanes 11 px wide with two pixel lines in the category colors
  (`pass` across the row, `in` into the node, `out` from it): a lane that shifts runs across the
  row's middle with two corners of 5 px, a line into or out of the node turns by a lane-wide
  quarter circle; a node that is a dot of radius 4, a ring of 5 for a merge and a ring of 6.5 for
  the checked-out commit; then the subject (medium for the checked-out commit) and right after it
  the ref badges: 18 px pills filled with the lane's category fill (a remote branch's with the
  purple fill) under `on_fill` text, with the kind's glyph (`git-branch`, `cloud`, `tag`) and the
  name, the checked-out branch's first; a remote branch whose local branch is at the same commit
  shows its glyph alone in a circle. The subject is cut before the badges. The author is left to
  the card. Each row is a button named by the subject, `Merge` for a merge and each ref (`Current
  branch main`, `Remote branch origin/main`, `Tag v1.0`). Pressing it, Enter or Space reports its
  hash (`GitGraphResponse::opened`); Up and Down move focus to the previous and next row, Home and
  End to the first and the last (UIC-GIT-GRAPH-1.2).
- **1.3** Hovering a row, or focusing it, opens its card after the hover card delay
  (RC-HOVER-CARD-1), named by the subject and laid out as the editor's hover: a list named
  `Contributors` with a row per person, each once in the first role: an avatar and the name, a
  `mailto:` link when the address is known; the author's row then a clock glyph, the date relative
  to `now` and the long date and time in parentheses (`(December 1, 2026 at 5:56 PM)`), another
  person's `(Co-author)` or `(Committer)` in italics; the subject and the rest of the message;
  with `stats`, the counts (`3 files changed, 12 insertions(+), 1 deletion(-)`, the insertions in
  the success color and the deletions in the danger color) under a rule; the refs; and under a
  rule the first seven characters of the hash with a copy button named `Copy commit hash` that
  copies the full one, then, where `commit_links` gives one, an external link with its label to
  its address (UIC-GIT-GRAPH-1.3).
- **1.4** The toolbar holds, with more than one repository, a menu button showing the shown
  repository's label (its tooltip `Repository`) whose menu lists the repositories with the shown
  one checked; with `branches`, a menu button with the branch glyph showing the branch or `All
  branches` (its tooltip `Branch`), whose menu offers every branch first, then the local and the
  remote branches under `Local` and `Remote`; a spinner while loading; and, when refreshable, a
  refresh button named `Refresh`, refused while loading. The response reports a picked repository,
  a picked branch and a refresh. `GitGraph::show` draws the toolbar over the graph when it has
  anything to show; `GitGraph::show_in` draws it in a dock segment's header, beside the title
  (UIC-GIT-GRAPH-1.4).
- **1.5** While failed, the graph says `The history could not be read.` as an alert, with a
  `Refresh` button when refreshable, and still lists the commits it was given under it; with no commits and not loading it says `No commits`. While
  loading the list is busy (UIC-GIT-GRAPH-1.5).

## RC-GIT-GRAPH-2 Reading

- **2.1** `read_git_log` reads the output of `git log --decorate=full --shortstat
  --format=<GIT_GRAPH_LOG_FORMAT>` into commits in the order Git wrote them, with the counts of
  `--shortstat`'s summary in the format's last field as `stats` (none for a merge): the refs (`HEAD ->
  refs/heads/x` the checked-out branch, `HEAD` a detached checkout, tags, local and remote
  branches, leaving out a remote's `HEAD`), the body without its `Co-authored-by:` trailers, which
  become co-authors, and the committer when someone else than the author committed. The same
  address, ignoring case, identifies one person even if the recorded names differ. A record
  without a hash is skipped. `read_git_branches` reads `git for-each-ref
  --format=<GIT_GRAPH_BRANCH_FORMAT> refs/heads refs/remotes`, local branches first, marking the
  checked-out one (UIC-GIT-GRAPH-2.1).
- **2.2** Reading is separate from the graph: a `GitGraphSource` gives a repository's branches
  and the commits of one branch or of all, as a `GitRead` that may be pending, so a source may run
  Git, call a server or read a file. `GitLogSource` runs Git through a `GitCommandRunner` with
  `for-each-ref` and `log --date-order --decorate=full --shortstat --max-count=<limit>`, then `--all` or
  `--end-of-options <branch>`, so a branch name never reads as an option (UIC-GIT-GRAPH-2.2).
- **2.3** `GitGraphController` reads the shown one of several repositories through a source,
  polled each frame (`poll`), and builds the graph (`graph`) with the repositories, the branches,
  the branch, the refresh button and whether it is reading or failed; `apply` takes the
  toolbar's picks. Each repository keeps its branch and history while another shows; picking a
  branch or refreshing reads again. A refresh or retry discards pending results from the
  previous read. A different branch can load while the previous history is still pending.
  Without repositories the graph shows `No commits` and has no toolbar. On the desktop,
  `GitProcessRunner` reads Git's English change counts under the C locale and runs `git` in
  the repository's directory on a thread of its own, so a read never holds a frame
  (UIC-GIT-GRAPH-2.3).
