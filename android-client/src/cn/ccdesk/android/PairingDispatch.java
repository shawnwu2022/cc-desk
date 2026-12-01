package cn.ccdesk.android;

import java.util.concurrent.atomic.AtomicInteger;

final class PairingDispatch {
    private static final int PREPARING = 0;
    private static final int DISPATCHED = 1;
    private static final int CANCELLED = 2;
    private final AtomicInteger state = new AtomicInteger(PREPARING);

    boolean begin() { return state.compareAndSet(PREPARING, DISPATCHED); }
    boolean cancelBeforeSend() { return state.compareAndSet(PREPARING, CANCELLED); }
    boolean cancelled() { return state.get() == CANCELLED; }
}
