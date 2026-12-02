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

    private static final class Entry<D, R> {
        final Source<D, R> source;
        final R row;
        final boolean open;
        final long activity;

        Entry(Source<D, R> source, R row, boolean open, long activity) {
            this.source = source;
            this.row = row;
            this.open = open;
            this.activity = activity;
        }
    }

    private List<Source<D, R>> displayed;
    private String query;
    private WorkbenchFilter filter;

    boolean alreadyPainted(List<Source<D, R>> current, String currentQuery, WorkbenchFilter currentFilter) {
        if (displayed == null || current == null || displayed.size() != current.size()
            || filter != currentFilter || !Objects.equals(query, currentQuery)) return false;
        for (int i = 0; i < displayed.size(); i++)
            if (!displayed.get(i).matches(current.get(i))) return false;
        return true;
    }

    void remember(List<Source<D, R>> current, String currentQuery, WorkbenchFilter currentFilter) {
        displayed = new ArrayList<>(current);
        query = currentQuery;
        filter = currentFilter;
    }

    void clear() {
        displayed = null;
        query = null;
        filter = null;
    }

    static <D, R> int paint(List<Source<D, R>> sources, String query, Predicate<R> includes,
            java.util.function.Function<R, String> title, Predicate<R> isOpen,
            ToLongFunction<R> activity, Painter<D, R> painter) {
        List<Entry<D, R>> ordered = new ArrayList<>();
        for (Source<D, R> source : sources) {
            boolean nameMatches = SessionTitleFilter.matches(query, source.name, null);
            for (R row : source.rows)
                if (includes.test(row) && (nameMatches || SessionTitleFilter.matches(query, null, title.apply(row))))
                    ordered.add(new Entry<>(source, row, isOpen.test(row), activity.applyAsLong(row)));
        }
        ordered.sort(java.util.Comparator.<Entry<D, R>, Boolean>comparing(entry -> !entry.open)
            .thenComparing((a, b) -> Long.compare(b.activity, a.activity)));
        for (Entry<D, R> entry : ordered) painter.paint(entry.source, entry.row);
        return ordered.size();
    }
}
