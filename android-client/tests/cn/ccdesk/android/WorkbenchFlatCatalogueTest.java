package cn.ccdesk.android;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;

public final class WorkbenchFlatCatalogueTest {
    private static final class Row {
        final long activity;
        final String title;
        final String lifecycle;
        Row(long activity, String title, String lifecycle) {
            this.activity = activity;
            this.title = title;
            this.lifecycle = lifecycle;
        }
    }

    private static WorkbenchFlatCatalogue.Source<String, Row> source(
            String local, String host, String relay, String name, List<Row> rows) {
        return new WorkbenchFlatCatalogue.Source<>(local, host, relay, local, name, rows);
    }

    private static void check(boolean value, String label) {
        if (!value) throw new AssertionError(label);
    }

    private static void repaintLimits(int devices) {
        int rowsPerDevice = 8192;
        List<WorkbenchFlatCatalogue.Source<String, Row>> sources = new ArrayList<>();
        List<WorkbenchFlatCatalogue.Source<String, Row>> samePublications = new ArrayList<>();
        for (int d = 0; d < devices; d++) {
            List<Row> rows = new ArrayList<>();
            for (int i = 0; i < rowsPerDevice; i++) rows.add(new Row(i, "matching", "open"));
            List<Row> snapshot = Collections.unmodifiableList(rows);
            String id = String.valueOf(d);
            sources.add(source(id, "host", "relay", "pc " + id, snapshot));
            samePublications.add(source(id, "host", "relay", "pc " + id, snapshot));
        }
        WorkbenchFlatCatalogue<String, Row> projection = new WorkbenchFlatCatalogue<>();
        int[] calls = {0};
        int initial = redraw(projection, sources, "", WorkbenchFilter.ALL, (source, row) -> calls[0]++);
        int repeated = redraw(projection, samePublications, "", WorkbenchFilter.ALL, (source, row) -> calls[0]++);
        check(initial == devices * rowsPerDevice && repeated == 0 && calls[0] == initial,
            "exact redraw should issue zero paints without dropping model rows");
        int query = redraw(projection, samePublications, "matching", WorkbenchFilter.ALL, (source, row) -> calls[0]++);
        int again = redraw(projection, sources, "matching", WorkbenchFilter.ALL, (source, row) -> calls[0]++);
        check(query == initial && again == 0 && calls[0] == initial * 2, "changed query paints once, same query reuses");
        System.out.println("flat catalogue " + devices + "×" + rowsPerDevice
            + ": initial=" + initial + ", unchanged=" + repeated + ", changed query=" + query + ", unchanged query=" + again);
    }

    private static int redraw(WorkbenchFlatCatalogue<String, Row> projection,
            List<WorkbenchFlatCatalogue.Source<String, Row>> sources, String query,
            WorkbenchFilter filter, WorkbenchFlatCatalogue.Painter<String, Row> paint) {
        if (projection.alreadyPainted(sources, query, filter)) return 0;
        int count = projection.paint(sources, query, row -> filter.includes(row.lifecycle),
            row -> row.title, row -> "open".equals(row.lifecycle), row -> row.activity, paint);
        projection.remember(sources, query, filter);
        return count;
    }

    public static void main(String[] args) {
        Row a = new Row(40, "duplicate", "closed"), b = new Row(30, "duplicate", "open");
        Row c = new Row(31, "first", "open"), d = new Row(30, "duplicate", "open");
        List<Row> left = Arrays.asList(a, b), right = Arrays.asList(c, d);
        var x = source("x", "host-x", "relay1", "Lan", left);
        var y = source("y", "host-y", "relay1", "Wan", right);
        var sources = Arrays.asList(x, y);
        WorkbenchFlatCatalogue<String, Row> projection = new WorkbenchFlatCatalogue<>();
        List<Row> rows = new ArrayList<>();
        List<String> devices = new ArrayList<>();
        int first = redraw(projection, sources, "", WorkbenchFilter.ALL,
            (source, row) -> { rows.add(row); devices.add(source.desktop); });
        check(first == 4 && rows.equals(Arrays.asList(c, b, d, a)), "open first, then descending activity with stable ties");
        check(devices.equals(Arrays.asList("y", "x", "y", "x")), "each paint retains exact source");
        rows.clear();
        check(redraw(projection, sources, "duplicate", WorkbenchFilter.OPEN,
                (source, row) -> rows.add(row)) == 2 && rows.equals(Arrays.asList(b, d)), "title plus lifecycle");
        rows.clear();
        check(redraw(projection, sources, "lan", WorkbenchFilter.ALL,
                (source, row) -> rows.add(row)) == 2 && rows.equals(Arrays.asList(b, a)), "device alias match preserves open-first order");
        check(!projection.alreadyPainted(sources, "missing", WorkbenchFilter.ALL), "query change");
        check(!projection.alreadyPainted(sources, "lan", WorkbenchFilter.CLOSED), "lifecycle change");
        check(!projection.alreadyPainted(Arrays.asList(y, x), "lan", WorkbenchFilter.ALL), "host order change");
        check(!projection.alreadyPainted(null, "lan", WorkbenchFilter.ALL), "archive, mixed, or unavailable not flat");
        check(!projection.alreadyPainted(Arrays.asList(source("x", "updated", "relay1", "Lan", left), y),
            "lan", WorkbenchFilter.ALL), "same local ID but host/authorization changed");
        check(!projection.alreadyPainted(Arrays.asList(source("x", "host-x", "relay2", "Lan", left), y),
            "lan", WorkbenchFilter.ALL), "relay changed");
        check(!projection.alreadyPainted(Arrays.asList(source("x", "host-x", "relay1", "Other", left), y),
            "lan", WorkbenchFilter.ALL), "alias changed");
        check(!projection.alreadyPainted(Arrays.asList(source("x", "host-x", "relay1", "Lan", new ArrayList<>(left)), y),
            "lan", WorkbenchFilter.ALL), "equal rows from another publication do not carry old callbacks");
        projection.clear();
        check(!projection.alreadyPainted(sources, "lan", WorkbenchFilter.ALL), "foreground/error invalidation");
        int[] orderingReads = {0};
        int[] titleReads = {0};
        java.util.function.Function<Row, String> title = row -> { titleReads[0]++; return row.title; };
        var reuse = new WorkbenchFlatCatalogue<String, Row>();
        var renamed = Arrays.asList(source("x", "host-x", "relay1", "Other", left), y);
        java.util.function.ToLongFunction<Row> rank = row -> { orderingReads[0]++; return row.activity; };
        reuse.paint(sources, "", row -> true, title, row -> "open".equals(row.lifecycle), rank,
            (origin, row) -> {});
        check(titleReads[0] == 0, "opening an unfiltered catalogue must not normalize titles");
        reuse.paint(sources, "duplicate", row -> true, title, row -> "open".equals(row.lifecycle), rank,
            (origin, row) -> {});
        reuse.paint(sources, "first", row -> true, title, row -> "open".equals(row.lifecycle), rank,
            (origin, row) -> check(row == c, "same visible title after query change"));
        check(titleReads[0] == 4, "search must not reread and normalize titles per query");
        check(orderingReads[0] == 4, "search must not recompute ordering for the same catalogue publication");
        reuse.paint(renamed, "other", row -> true, title, row -> "open".equals(row.lifecycle), rank,
            (origin, row) -> {});
        check(orderingReads[0] == 8, "changed source identity must rebuild the ordering");
        reuse.clear();
        reuse.paint(sources, "", row -> true, title, row -> "open".equals(row.lifecycle), rank,
            (origin, row) -> {});
        check(orderingReads[0] == 12, "cleared scope must rebuild without retaining old source rows");
        repaintLimits(1);
        repaintLimits(32);
    }
}
