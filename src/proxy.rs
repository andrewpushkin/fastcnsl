//! Sends events from other threads (terminal output, the AI, remote
//! commands, theme changes) to the window. The window's task receives
//! them in order and handles each on the UI thread.

/// The sending end; cheap to clone, usable from any thread.
pub struct EventLoopProxy<T> {
    tx: async_channel::Sender<T>,
}

impl<T> Clone for EventLoopProxy<T> {
    fn clone(&self) -> Self {
        Self { tx: self.tx.clone() }
    }
}

/// The window is gone; the event comes back.
#[derive(Debug)]
pub struct EventLoopClosed<T>(pub T);

impl<T> EventLoopProxy<T> {
    pub fn send_event(&self, event: T) -> Result<(), EventLoopClosed<T>> {
        self.tx.try_send(event).map_err(|e| EventLoopClosed(e.into_inner()))
    }
}

/// A proxy and the receiving end the window reads from.
pub fn channel<T>() -> (EventLoopProxy<T>, async_channel::Receiver<T>) {
    let (tx, rx) = async_channel::unbounded();
    (EventLoopProxy { tx }, rx)
}

#[cfg(test)]
mod tests {
    #[test]
    fn events_arrive_in_order_and_a_closed_window_returns_them() {
        let (proxy, rx) = super::channel();
        proxy.send_event(1).unwrap();
        proxy.clone().send_event(2).unwrap();
        assert_eq!((rx.try_recv().unwrap(), rx.try_recv().unwrap()), (1, 2));
        drop(rx);
        assert_eq!(proxy.send_event(3).unwrap_err().0, 3);
    }
}
