package cn.ccdesk.android;

public final class PairingDispatchTest {
    public static void main(String[] args) {
        PairingDispatch local = new PairingDispatch();
        if (!local.cancelBeforeSend() || local.begin() || local.begin())
            throw new AssertionError("Cancellation during local preparation must prevent sending the invitation");

        PairingDispatch dispatched = new PairingDispatch();
        if (!dispatched.begin() || dispatched.begin() || dispatched.cancelBeforeSend())
            throw new AssertionError("An already dispatched request requires the normal cancellation path");

        PairingDispatch replacement = new PairingDispatch();
        if (!replacement.begin())
            throw new AssertionError("Cancellation must stay bound to its original invitation");

        System.out.println("PairingDispatch: local cancellation, single dispatch, attempt isolation passed");
    }
}
