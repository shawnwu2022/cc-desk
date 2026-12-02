package cn.ccdesk.android;

import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.function.Predicate;
import java.util.function.ToLongFunction;

final class WorkbenchFlatCatalogue<D, R> {
    static final class Source<D, R> {
        final Object localId, host, relay;
        final D desktop;
        final String name;
        final List<R> rows;

        Source(Object localId, Object host, Object relay, D desktop, String name, List<R> rows) {
            this.localId = localId;
            this.host = host;
            this.relay = relay;
            this.desktop = desktop;
            this.name = name;
            this.rows = rows;
        }

        boolean matches(Source<D, R> other) {
            return rows == other.rows && localId.equals(other.localId) && host.equals(other.host)
                && relay.equals(other.relay) && name.equals(other.name);
        }
    }

    interface Painter<D, R> {
        void paint(Source<D, R> source, R row);
    }

    private static final class Entry<R> {
        final int sourceIndex;
        final R row;
        final boolean open;
        final long activity;
        private String searchTitle;

        Entry(int sourceIndex, R row, boolean open, long activity) {
            this.sourceIndex = sourceIndex;
            this.row = row;
            this.open = open;
            this.activity = activity;
        }

        boolean matchesTitle(String query, java.util.function.Function<R, String> title) {
            if (searchTitle == null) searchTitle = SessionTitleFilter.normalize(title.apply(row));
            return searchTitle.contains(query);
        }
    }

    private List<Source<D, R>> orderedSources;
    private List<Entry<R>> ordered;
    private List<Source<D, R>> displayed;
    private String query;
    private WorkbenchFilter filter;

    boolean alreadyPainted(List<Source<D, R>> current, String currentQuery, WorkbenchFilter currentFilter) {

        return filter == currentFilter && Objects.equals(query, currentQuery) && sameSources(displayed, current);
    }

    private boolean sameSources(List<Source<D, R>> before, List<Source<D, R>> current) {
        if (before == null || current == null || before.size() != current.size()) return false;
        for (int i = 0; i < before.size(); i++)
            if (!before.get(i).matches(current.get(i))) return false;
        return true;
    }

    void remember(List<Source<D, R>> current, String currentQuery, WorkbenchFilter currentFilter) {
        displayed = new ArrayList<>(current);
        query = currentQuery;
        filter = currentFilter;
    }

    void clear() {
        orderedSources = null;
        ordered = null;
        forgetDisplay();
    }

    void forgetDisplay() {
        displayed = null;
        query = null;
        filter = null;
    }

private void prepareOrder(List<Source<D, R>> sources, Predicate<R> isOpen, ToLongFunction<R> activity) {
        if (sameSources(orderedSources, sources)) return;
        List<Entry<R>> next = new ArrayList<>();
        for (int i = 0; i < sources.size(); i++) {
            for (R row : sources.get(i).rows)
                next.add(new Entry<>(i, row, isOpen.test(row), activity.applyAsLong(row)));
        }
        next.sort(java.util.Comparator.<Entry<R>, Boolean>comparing(entry -> !entry.open)
            .thenComparing((a, b) -> Long.compare(b.activity, a.activity)));
        orderedSources = new ArrayList<>(sources);
        ordered = next;
    }

    int paint(List<Source<D, R>> sources, String query, Predicate<R> includes,
            java.util.function.Function<R, String> title, Predicate<R> isOpen,
            ToLongFunction<R> activity, Painter<D, R> painter) {
        prepareOrder(sources, isOpen, activity);
        boolean[] nameMatches = new boolean[sources.size()];
        for (int i = 0; i < sources.size(); i++)
            nameMatches[i] = SessionTitleFilter.matches(query, sources.get(i).name, null);
        int matched = 0;
        for (Entry<R> entry : ordered) {
            if (includes.test(entry.row) && (nameMatches[entry.sourceIndex]
                    || entry.matchesTitle(query, title))) {
                painter.paint(sources.get(entry.sourceIndex), entry.row);
                matched++;
            }
        }
        return matched;
    }
}
