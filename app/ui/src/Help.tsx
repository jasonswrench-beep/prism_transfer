// Help: the guide and one page for each format, from docs/guide, so the program and the documents say the same.

import { useState, type ReactNode } from 'react';
import { releases } from './bridge';
import { Choice, Modal } from './parts';

const files = import.meta.glob('../../../docs/guide/*.md', { query: '?raw', import: 'default', eager: true }) as Record<string, string>;
const page = (n: string) => files[`../../../docs/guide/${n}.md`] ?? '';
const PAGES = ['guide', 'spss', 'stata', 'sas', 'r', 'pstat', 'jasp', 'excel', 'csv', 'qdpx', 'qdc', 'transcript'];
const title = (n: string) => (n === 'guide' ? 'Short guide' : page(n).split('\n', 1)[0]!.replace(/^# /, ''));

function inline(s: string): ReactNode[] {
  return s.split(/(\*\*[^*]+\*\*|`[^`]+`)/).map((p, i) => (p.startsWith('**') ? <strong key={i}>{p.slice(2, -2)}</strong> : p.startsWith('`') ? <code key={i}>{p.slice(1, -1)}</code> : p));
}

/** The few kinds of Markdown the guide uses. */
export function Markdown(props: { text: string }) {
  const blocks = props.text.replace(/\r/g, '').trim().split(/\n\n+/);
  return (
    <>
      {blocks.map((b, i) => {
        const lines = b.split('\n');
        if (b.startsWith('# ')) return null;
        if (b.startsWith('## ')) return <h3 key={i}>{inline(b.slice(3))}</h3>;
        if (b.startsWith('- ')) return <ul key={i}>{lines.map((l, k) => <li key={k}>{inline(l.slice(2))}</li>)}</ul>;
        if (/^\d+\. /.test(b)) return <ol key={i}>{lines.map((l, k) => <li key={k}>{inline(l.replace(/^\d+\. /, ''))}</li>)}</ol>;
        if (b.startsWith('|')) {
          const rows = lines.map((l) => l.split('|').slice(1, -1).map((c) => c.trim()));
          return (
            <table key={i}>
              <thead>
                <tr>{rows[0]!.map((c) => <th key={c} scope="col">{c}</th>)}</tr>
              </thead>
              <tbody>{rows.slice(2).map((r) => <tr key={r[0]}>{r.map((c, k) => <td key={k}>{inline(c)}</td>)}</tr>)}</tbody>
            </table>
          );
        }
        return <p key={i}>{inline(b)}</p>;
      })}
    </>
  );
}

export function Help(props: { close: () => void; theme: string; setTheme: (t: string) => void; version: string; start?: string }) {
  const [at, setAt] = useState(PAGES.includes(props.start ?? '') ? props.start! : 'guide');
  return (
    <Modal title="Help" close={props.close} wide>
      <div className="help">
        <nav aria-label="Help pages">
          {PAGES.map((p) => (
            <button key={p} type="button" className="page" aria-current={p === at ? 'page' : undefined} onClick={() => setAt(p)}>
              {title(p)}
            </button>
          ))}
        </nav>
        <article tabIndex={0} aria-label={title(at)} key={at}>
          <h2>{page(at).split('\n', 1)[0]!.replace(/^# /, '')}</h2>
          <Markdown text={page(at)} />
        </article>
      </div>
      <div className="row foot">
        <Choice label="Look" value={props.theme} set={props.setTheme} options={[['auto', 'Same as this computer'], ['light', 'Light'], ['dark', 'Dark'], ['contrast', 'High contrast']]} />
        <span className="muted grow">Prism Transfer {props.version}</span>
        <button type="button" onClick={() => void releases()}>
          Check for updates
        </button>
        <button type="button" className="primary" onClick={props.close}>
          Close
        </button>
      </div>
    </Modal>
  );
}
