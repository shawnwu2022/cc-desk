package cn.ccdesk.android;

public final class SharedCatalogueProgressTest {
    public static void main(String[] args) {
        int limit = SharedCatalogueProgress.FAST_RETRY_LIMIT;
        expect(SharedCatalogueProgress.READING, false, 0);
        expect(SharedCatalogueProgress.PREPARING, true, 0);
        for (int attempts = 1; attempts < limit; attempts++) {
            expect(SharedCatalogueProgress.PREPARING, true, attempts);
            expect(SharedCatalogueProgress.PREPARING, false, attempts);
        }
        expect(SharedCatalogueProgress.STILL_WAITING, true, limit);
        expect(SharedCatalogueProgress.STILL_WAITING, false, limit);
        expect(SharedCatalogueProgress.STILL_WAITING, true, limit + 1);
        expect(SharedCatalogueProgress.READING, false, 0);
        java.util.UUID projects = new java.util.UUID(0, 1);
        java.util.UUID other = new java.util.UUID(0, 2);
        if (SharedCatalogueProgress.mayStartAutomaticRead(projects, projects)
            || !SharedCatalogueProgress.mayStartAutomaticRead(other, projects)
            || !SharedCatalogueProgress.mayStartAutomaticRead(projects, null))
            throw new AssertionError("Only the exact selected project computer pauses background session reads");
        System.out.println("Shared catalogue status: initial fetch, stable retries, exhaustion and reset passed");
    }

    private static void expect(SharedCatalogueProgress expected, boolean preparing, int attempts) {
        if (SharedCatalogueProgress.forRead(preparing, attempts) != expected)
            throw new AssertionError("Unexpected status at attempt " + attempts + ", preparing=" + preparing);
    }
}
