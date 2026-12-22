// Small pieces the screens share.

import { useEffect, useRef, useState, type ReactNode } from 'react';
import { call } from './bridge';
import type { Finding } from './types';

/** Each sign has its own shape, and stands beside the word it means. */
export function Sign(props: { is: 'ok' | 'changed' | 'lost' | 'info' }) {
  const d = {
    ok: 'M3.5 8.5l3 3 6-7',
    changed: 'M3 6h9M9.5 3.5L12 6M13 10H4M6.5 7.5',
    lost: 'M8 2.5L14 13H2zM8 6.5v3M8 11.3v.2',
    info: 'M8 7.3v4M8 4.7v.2M8 1.8a6.2 6.2 0 100 12.4A6.2 6.2 0 008 1.8z',
  }[props.is];
  return (
    <svg className={`sign ${props.is}`} width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <path d={d} fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

const HEADS = [
  ['lost', 'Lost', 'lost'],
  ['changed', 'Changed', 'changed'],
  ['kept', 'Good to know', 'info'],
] as const;

export function Findings(props: { list: Finding[] }) {
  return (
    <div className="findings">
      {HEADS.map(([kind, head, sign]) => {
        const by = new Map<string, Finding[]>();
        for (const f of props.list) if (f.kind === kind) by.set(f.what, [...(by.get(f.what) ?? []), f]);
        if (!by.size) return null;
        return (
          <section key={kind}>
            <h3>
              <Sign is={sign} /> {head}
            </h3>
            <ul>
              {[...by].map(([what, all]) => {
                const who = all.flatMap((f) => (f.subject === null ? [] : [f.subject]));
                const n = all.reduce((a, f) => a + f.count, 0);
                return (
                  <li key={what}>
                    {what}
                    {n > 1 && who.length < 2 ? ` (${n.toLocaleString('en-US')})` : ''}
                    {who.length > 0 && (
                      <span className="who">
                        {who.slice(0, 40).join(', ')}
                        {who.length > 40 ? ` and ${(who.length - 40).toLocaleString('en-US')} more` : ''}
                      </span>
                    )}
                  </li>
                );
              })}
            </ul>
          </section>
        );
      })}
    </div>
  );
}

/** A button that opens and closes what is under it. */
export function Fold(props: { title: string; note?: string; children: ReactNode; start?: boolean; className?: string }) {
  const [open, setOpen] = useState(props.start ?? false);
  return (
    <div className={`fold ${props.className ?? ''}`}>
      <button type="button" className="foldhead" aria-expanded={open} onClick={() => setOpen(!open)}>
        <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
          <path d={open ? 'M2 4l4 4 4-4' : 'M4 2l4 4-4 4'} fill="none" stroke="currentColor" strokeWidth="1.8" />
        </svg>
        {props.title}
        {props.note && <span className="muted">{props.note}</span>}
      </button>
      {open && <div className="foldbody">{props.children}</div>}
    </div>
  );
}

/** Progress of long work, shown only when it is long. */
export function Working(props: { what: string }) {
  const [at, setAt] = useState<{ permille: number; doing: string } | null>(null);
  const [stopping, setStopping] = useState(false);
  useEffect(() => {
    const t = window.setInterval(() => void call<{ permille: number; doing: string }>('progress').then(setAt, () => {}), 400);
    return () => window.clearInterval(t);
  }, []);
  return (
    <div className="working">
      <div className="row">
        <span role="status">
          {stopping ? 'Stopping' : props.what}
          {at?.doing ? ` ${at.doing}` : ''}
        </span>
        <button
          type="button"
          disabled={stopping}
          onClick={() => {
            setStopping(true);
            void call('cancel');
          }}
        >
          Cancel
        </button>
      </div>
      <progress aria-label={props.what} max={1000} value={at && at.permille > 0 ? at.permille : undefined} />
    </div>
  );
}

export function Modal(props: { title: string; close: () => void; children: ReactNode; wide?: boolean }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const d = ref.current;
    d?.showModal();
    return () => d?.close();
  }, []);
  return (
    <dialog
      ref={ref}
      className={props.wide ? 'wide' : ''}
      aria-labelledby="dialog-title"
      onCancel={(e) => {
        e.preventDefault();
        props.close();
      }}
    >
      <h2 id="dialog-title">{props.title}</h2>
      {props.children}
    </dialog>
  );
}

export function Choice(props: { label: string; value: string; set: (v: string) => void; options: [string, string][]; note?: string }) {
  return (
    <label className="field">
      <span>{props.label}</span>
      <select value={props.value} onChange={(e) => props.set(e.target.value)}>
        {props.options.map(([v, t]) => (
          <option key={v} value={v}>
            {t}
          </option>
        ))}
      </select>
      {props.note && <small className="muted">{props.note}</small>}
    </label>
  );
}
