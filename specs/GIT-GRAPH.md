# Git graph

Reference: ui-components `specs/GIT-GRAPH.md`, `labs/reference/git-graph.css`. A commit history
after the source control graph of a code editor. Not ported: the branch menu's filter above ten
branches (the menu has no filter field), and the visually hidden ref names (in egui a row's button
names its refs itself).

## RC-GIT-GRAPH-1 Graph

- **1.1** `order_git_commits` orders commits given in any order so that each comes before its
  parents, newest first among those that may come next, as `git log --date-order` does; a commit
  whose hash repeats keeps its first entry. `layout_git_graph` lays them out in lanes counted from
  0 at the start edge: a commit takes the leftmost lane waiting for it, or the first free one;
  every other lane waiting for it ends in its node; its first parent continues its lane, and each
  other parent joins the lane already waiting for it or opens a new lane after the commit's, with
  the next color slot. Every line and node keeps its lane's slot, wrapped at `color_count` (10 by
  default). `GitGraph` orders and lays out the commits it is given itself (UIC-GIT-GRAPH-1.1).
- **1.2** `GitGraph` draws a list named by its label with a 22 px row per commit: the cell, in
  lanes 14.67 px wide (ui-components' 16 by 24 view box at the row's height), with two pixel
  lines in the category colors (`pass` across the row, `in` into the node, `out` from it, an S
  curve between two lanes), a node that is a filled dot, a ring for a merge and a thick ring for
  the checked-out commit; then the subject (medium for the checked-out commit), the author's name
  in small muted text, and at the row's end the ref chips: 16 px pills bordered in the lane's
  color with the kind's glyph (`git-branch`, `cloud`, `tag`) and the name, the checked-out
  branch's first and tinted with the lane's color. The author's name is cut first, then the
  subject. Each row is a button named by the subject, the author, `Merge` for a merge and each
  ref (`Current branch main`, `Remote branch origin/main`, `Tag v1.0`). Pressing it, Enter or
  Space reports its hash (`GitGraphResponse::opened`); Up and Down move focus to the previous and
  next row, Home and End to the first and the last (UIC-GIT-GRAPH-1.2).
- **1.3** Hovering a row, or focusing it, opens its card after the hover card delay
  (RC-HOVER-CARD-1), named by the subject: the author's avatar, the summary (`Maria Santos and 2
  others`) and the date as a relative time to `now`; the subject and the rest of the message; the
  contributors, a group named `Contributors`, one row per person with an avatar, the name, the
  address when known and the role (`Author`, `Co-author`, `Committer`), each person once in the
  first role; the refs; and the first seven characters of the hash with a copy button named `Copy
  commit hash` that copies the full one (UIC-GIT-GRAPH-1.3).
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
  `Refresh` button when refreshable; with no commits and not loading it says `No commits`. While
  loading the list is busy (UIC-GIT-GRAPH-1.5).

## RC-GIT-GRAPH-2 Reading

- **2.1** `read_git_log` reads the output of `git log --decorate=full
  --format=<GIT_GRAPH_LOG_FORMAT>` into commits in the order Git wrote them: the refs (`HEAD ->
  refs/heads/x` the checked-out branch, `HEAD` a detached checkout, tags, local and remote
  branches, leaving out a remote's `HEAD`), the body without its `Co-authored-by:` trailers, which
  become co-authors, and the committer when someone else than the author committed. A record
  without a hash is skipped. `read_git_branches` reads `git for-each-ref
  --format=<GIT_GRAPH_BRANCH_FORMAT> refs/heads refs/remotes`, local branches first, marking the
  checked-out one (UIC-GIT-GRAPH-2.1).
- **2.2** Reading is separate from the graph: a `GitGraphSource` gives a repository's branches
  and the commits of one branch or of all, as a `GitRead` that may be pending, so a source may run
  Git, call a server or read a file. `GitLogSource` runs Git through a `GitCommandRunner` with
  `for-each-ref` and `log --date-order --decorate=full --max-count=<limit>`, then `--all` or
  `--end-of-options <branch>`, so a branch name never reads as an option (UIC-GIT-GRAPH-2.2).
- **2.3** `GitGraphController` reads the shown one of several repositories through a source,
  polled each frame (`poll`), and builds the graph (`graph`) with the repositories, the branches,
  the branch, the refresh button and whether it is reading or failed; `apply` takes the
  toolbar's picks. Each repository keeps its branch and history while another shows; picking a
  branch or refreshing reads again. On the desktop, `GitProcessRunner` runs the `git` program in
  the repository's directory on a thread of its own, so a read never holds a frame
  (UIC-GIT-GRAPH-2.3).
