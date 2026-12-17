import { useCallback, useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import { Icon } from "./Icon";
import { ToastContext } from "./toastContext";
import type { Notify, ToastTone } from "./toastContext";
import "./components.css";

interface ToastItem {
  id: number;
  message: string;
  tone: ToastTone;
}

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const nextId = useRef(0);
  const timers = useRef(new Set<number>());
  const unmounted = useRef(false);

  // A toast's timer ends with the provider, which a session's end unmounts.
  useEffect(() => {
    unmounted.current = false;
    const pending = timers.current;
    return () => {
      unmounted.current = true;
      pending.forEach((timer) => window.clearTimeout(timer));
    };
  }, []);

  const dismiss = useCallback((id: number) => {
    setToasts((current) => current.filter((t) => t.id !== id));
  }, []);

  const notify = useCallback<Notify>(
    (message, tone = "success") => {
      // A closure can hold `notify` past the unmount; no cleanup would clear its timer.
      if (unmounted.current) return;
      const id = nextId.current++;
      setToasts((current) => [...current.slice(-2), { id, message, tone }]);
      const timer = window.setTimeout(
        () => {
          timers.current.delete(timer);
          dismiss(id);
        },
        tone === "success" ? 4000 : 8000,
      );
      timers.current.add(timer);
    },
    [dismiss],
  );

  return (
    <ToastContext.Provider value={notify}>
      {children}
      <div className="hd-toasts" role="status" aria-live="polite">
        {toasts.map((toast) => (
          <div key={toast.id} className={`hd-toast hd-toast--${toast.tone}`}>
            <Icon name={toast.tone === "success" ? "check" : "alert"} size={16} strokeWidth={2} />
            <span>{toast.message}</span>
            <button
              type="button"
              className="hd-toast__close"
              aria-label="Dismiss"
              onClick={() => dismiss(toast.id)}
            >
              <Icon name="close" size={14} />
            </button>
          </div>
        ))}
      </div>
    </ToastContext.Provider>
  );
}
