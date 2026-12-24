// What sits under More options. Every section reads and writes the same saved transfer.

import { useEffect, useMemo, useState } from 'react';
import { call, pickFolder, pickSave, problem } from './bridge';
import { FormatMenu } from './FormatMenu';
import { Choice, Findings, Fold, Sign, Working } from './parts';
import type { FolderDone, Format, Opened, Saved } from './types';

export type Edit = (change: (s: Saved) => Saved) => void;
interface Props {
  info: Opened;
  saved: Saved;
  edit: Edit;
}

/** Leaves out what is empty, so a saved transfer holds only what was set. */
export function tidy<T extends object>(o: T): T | undefined {
  const kept = Object.entries(o).filter(([, v]) => v !== undefined && v !== '' && v !== null && !(typeof v === 'object' && Object.keys(v).length === 0));
  return kept.length ? (Object.fromEntries(kept) as T) : undefined;
}

type Page =
  | { columns: [string, string][]; rows: (string | null)[][]; first: number; of: number; cases: number; page: number }
  | { codes: { name: string; depth: number; color: string; definition: string; group: boolean }[]; sources?: { name: string; kind: string; codings: number }[] };

export function Preview(props: { saved: Saved }) {
  const [page, setPage] = useState<Page | null>(null);
  const [first, setFirst] = useState(0);
  const [wrong, setWrong] = useState('');
  const input = JSON.stringify(props.saved.input);
  useEffect(() => {
    let live = true;
    call<Page>('preview', { input: JSON.parse(input), first }).then(
      (p) => live && setPage(p),
      (e) => live && setWrong(problem(e).message),
    );
    return () => {
      live = false;
    };
  }, [input, first]);
  if (wrong) return <p>{wrong}</p>;
  if (!page) return <p className="muted">Reading</p>;
  if ('codes' in page) {
    return (
      <div className="twolists">
        <section aria-label="Codes">
          <h3>Codes ({page.codes.length})</h3>
          <ul className="codes" tabIndex={0} aria-label="Codes">
            {page.codes.map((c, i) => (
              <li key={i} style={{ paddingLeft: `${c.depth * 1.1}rem` }} title={c.definition || undefined}>
                <span className="swatch" style={{ background: /^#[0-9a-f]{3,6}$/i.test(c.color) ? c.color : 'transparent' }} aria-hidden="true" />
                {c.name}
                {c.group && <span className="muted"> group</span>}
              </li>
            ))}
          </ul>
        </section>
        {page.sources && (
          <section aria-label="Documents">
            <h3>Documents ({page.sources.length})</h3>
            <ul className="codes" tabIndex={0} aria-label="Documents">
              {page.sources.map((s, i) => (
                <li key={i}>
                  {s.name} <span className="muted">{s.kind}, {s.codings === 1 ? '1 coding' : `${s.codings} codings`}</span>
                </li>
              ))}
            </ul>
          </section>
        )}
      </div>
    );
  }
  const last = Math.min(page.first + page.page, page.of);
  return (
    <>
      <div className="tablewrap" tabIndex={0} role="region" aria-label="The first cases">
        <table className="data">
          <thead>
            <tr>
              <th scope="col">Case</th>
              {page.columns.map(([n, l]) => (
                <th key={n} scope="col">
                  {n}
                  {l && <small title={l}>{l}</small>}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {page.rows.map((r, i) => (
              <tr key={i}>
                <th scope="row">{i + 1}</th>
                {r.map((v, k) => <td key={k} title={v ?? undefined}>{v ?? <span className="muted">missing</span>}</td>)}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className="row">
        <span className="muted grow">
          Cases 1 to {page.rows.length} of {page.cases.toLocaleString('en-US')}. Variables {page.of ? page.first + 1 : 0} to {last} of {page.of.toLocaleString('en-US')}.
        </span>
        {page.of > page.page && (
          <>
            <button type="button" disabled={page.first === 0} onClick={() => setFirst(page.first - page.page)}>
              Earlier variables
            </button>
            <button type="button" disabled={last >= page.of} onClick={() => setFirst(last)}>
              More variables
            </button>
          </>
        )}
      </div>
    </>
  );
}

export function Variables({ info, saved, edit }: Props) {
  const [find, setFind] = useState('');
  const [shown, setShown] = useState(100);
  const v = saved.variables ?? {};
  const drop = useMemo(() => {
    const keep = v.keep?.length ? new Set(v.keep.map((n) => n.toLowerCase())) : null;
    const gone = new Set((v.drop ?? []).map((n) => n.toLowerCase()));
    return new Set(info.variables.filter((x) => gone.has(x.name.toLowerCase()) || (keep && !keep.has(x.name.toLowerCase()))).map((x) => x.name));
  }, [info, v.keep, v.drop]);
  const q = find.trim().toLowerCase();
  const fits = info.variables.filter((x) => !q || x.name.toLowerCase().includes(q) || x.label.toLowerCase().includes(q));
  const set = (names: string[], on: boolean) => {
    const next = new Set(drop);
    for (const n of names) if (on) next.delete(n);
    else next.add(n);
    edit((s) => ({ ...s, variables: tidy({ rename: s.variables?.rename, drop: [...next] }) }));
  };
  const rename = (n: string, to: string) =>
    edit((s) => {
      const r = { ...s.variables?.rename };
      if (to && to !== n) r[n] = to;
      else delete r[n];
      return { ...s, variables: tidy({ ...s.variables, rename: r }) };
    });
  return (
    <>
      <div className="row">
        <input type="search" className="grow" aria-label="Find a variable" placeholder="Find a variable" value={find} onChange={(e) => setFind(e.target.value)} />
        <button type="button" onClick={() => set(fits.map((x) => x.name), true)}>
          Keep {q ? 'these' : 'all'}
        </button>
        <button type="button" onClick={() => set(fits.map((x) => x.name), false)}>
          Leave out {q ? 'these' : 'all'}
        </button>
      </div>
      <p className="muted" role="status">
        {(info.variables.length - drop.size).toLocaleString('en-US')} of {info.variables.length.toLocaleString('en-US')} go across.
      </p>
      <div className="tablewrap" tabIndex={0} role="region" aria-label="Variables">
        <table className="vars">
          <thead>
            <tr>
              <th scope="col">Keep</th>
              <th scope="col">Name</th>
              <th scope="col">New name</th>
              <th scope="col">Label</th>
              <th scope="col">Type</th>
            </tr>
          </thead>
          <tbody>
            {fits.slice(0, shown).map((x) => (
              <tr key={x.name} className={drop.has(x.name) ? 'out' : ''}>
                <td>
                  <input type="checkbox" aria-label={`Keep ${x.name}`} checked={!drop.has(x.name)} onChange={(e) => set([x.name], e.target.checked)} />
                </td>
                <th scope="row">{x.name}</th>
                <td>
                  <input aria-label={`New name for ${x.name}`} value={v.rename?.[x.name] ?? ''} placeholder="Same" disabled={drop.has(x.name)} onChange={(e) => rename(x.name, e.target.value)} />
                </td>
                <td>{x.label}</td>
                <td>{x.type}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {fits.length > shown && (
        <button type="button" onClick={() => setShown(shown + 200)}>
          Show more ({(fits.length - shown).toLocaleString('en-US')} left)
        </button>
      )}
    </>
  );
}

interface Rule {
  name: string;
  op: string;
  value: string;
}
const OPS: [string, string][] = [['=', 'is'], ['!=', 'is not'], ['>', 'is more than'], ['>=', 'is at least'], ['<', 'is less than'], ['<=', 'is at most'], ['in', 'is one of'], ['missing', 'is missing'], ['there', 'is not missing']];

export function written(rules: Rule[], join: string, info: Opened): string {
  const parts = rules.flatMap((r) => {
    const v = info.variables.find((x) => x.name.toLowerCase() === r.name.trim().toLowerCase());
    if (!v) return [];
    const name = `\`${v.name.replaceAll('`', '``')}\``;
    if (r.op === 'missing') return [`missing(${name})`];
    if (r.op === 'there') return [`not missing(${name})`];
    if (!r.value.trim()) return [];
    const value = (x: string) => (!v.text && /^[-+]?(\d+\.?\d*|\.\d+)$/.test(x.trim()) ? x.trim() : `"${x.trim().replaceAll('"', '""')}"`);
    return [r.op === 'in' ? `${name} in (${r.value.split(',').filter((x) => x.trim()).map(value).join(', ')})` : `${name} ${r.op} ${value(r.value)}`];
  });
  return parts.join(` ${join} `);
}

export function Cases({ info, saved, edit }: Props) {
  const where = saved.cases?.where ?? '';
  const [rules, setRules] = useState<Rule[]>([{ name: '', op: '=', value: '' }]);
  const [join, setJoin] = useState('and');
  const [byHand, setByHand] = useState(where !== '');
  const cases = (c: Partial<NonNullable<Saved['cases']>>) => edit((s) => ({ ...s, cases: tidy({ ...s.cases, ...c }) }));
  const build = (r: Rule[], j = join) => {
    setRules(r);
    setJoin(j);
    cases({ where: written(r, j, info) || undefined });
  };
  const sample = saved.cases?.sample;
  const kind = sample === undefined ? 'all' : typeof sample === 'string' ? 'share' : 'count';
  return (
    <>
      <fieldset>
        <legend>Keep the cases where</legend>
        {byHand ? (
          <label className="field">
            <span className="sr-only">Filter</span>
            <input value={where} spellCheck={false} placeholder="age >= 18 and not missing(trust)" onChange={(e) => cases({ where: e.target.value || undefined })} />
            <small className="muted">Use =, !=, &lt;, &lt;=, &gt;, &gt;=, in (1, 2), missing(name), and, or, not, and brackets. Put text in quotes.</small>
          </label>
        ) : (
          rules.map((r, i) => {
            const put = (c: Partial<Rule>) => build(rules.map((x, k) => (k === i ? { ...x, ...c } : x)));
            const v = info.variables.find((x) => x.name.toLowerCase() === r.name.trim().toLowerCase());
            return (
              <div className="row rule" key={i}>
                {i > 0 && (
                  <select aria-label="How the conditions go together" value={join} onChange={(e) => build(rules, e.target.value)}>
                    <option value="and">and</option>
                    <option value="or">or</option>
                  </select>
                )}
                <input aria-label="Variable" list="variable-names" placeholder="Variable" value={r.name} aria-invalid={r.name !== '' && !v} onChange={(e) => put({ name: e.target.value })} />
                <select aria-label="Condition" value={r.op} onChange={(e) => put({ op: e.target.value })}>
                  {OPS.map(([o, t]) => (
                    <option key={o} value={o}>
                      {t}
                    </option>
                  ))}
                </select>
                {r.op !== 'missing' && r.op !== 'there' && (
                  <>
                    <input aria-label="Value" list={v?.labels.length ? `values-${i}` : undefined} placeholder={r.op === 'in' ? '1, 2, 3' : v?.type === 'date' ? '2026-12-21' : 'Value'} value={r.value} onChange={(e) => put({ value: e.target.value })} />
                    <datalist id={`values-${i}`}>
                      {v?.labels.map(([x, l]) => (
                        <option key={x} value={x}>
                          {l}
                        </option>
                      ))}
                    </datalist>
                  </>
                )}
                <button type="button" aria-label={`Remove condition ${i + 1}`} onClick={() => build(rules.length > 1 ? rules.filter((_, k) => k !== i) : [{ name: '', op: '=', value: '' }])}>
                  Remove
                </button>
              </div>
            );
          })
        )}
        {!byHand && rules.some((r) => (r.name || r.value) && !written([r], join, info)) && (
          <p role="status">
            <Sign is="changed" /> A condition is not finished, so it is not used yet.
          </p>
        )}
        <datalist id="variable-names">
          {info.variables.slice(0, 1000).map((v) => (
            <option key={v.name} value={v.name}>
              {v.label}
            </option>
          ))}
        </datalist>
        <div className="row">
          {!byHand && (
            <button type="button" onClick={() => setRules([...rules, { name: '', op: '=', value: '' }])}>
              Add a condition
            </button>
          )}
          <button
            type="button"
            className="link"
            onClick={() => {
              if (byHand) build([{ name: '', op: '=', value: '' }]);
              setByHand(!byHand);
            }}
          >
            {byHand ? 'Start again with lists' : 'Write it myself'}
          </button>
        </div>
      </fieldset>
      <fieldset>
        <legend>Sample</legend>
        <div className="row">
          <select aria-label="How many cases" value={kind} onChange={(e) => cases({ sample: { all: undefined, count: 100, share: '10%' }[e.target.value], seed: e.target.value === 'all' ? undefined : (saved.cases?.seed ?? 1) })}>
            <option value="all">All of them</option>
            <option value="count">A number of cases</option>
            <option value="share">A share of the cases</option>
          </select>
          {kind !== 'all' && (
            <>
              <label>
                {kind === 'count' ? 'Cases ' : 'Percent '}
                <input
                  type="number"
                  min={0}
                  max={kind === 'share' ? 100 : undefined}
                  value={typeof sample === 'string' ? sample.replace('%', '') : sample}
                  onChange={(e) => {
                    const n = Math.max(0, Number(e.target.value) || 0);
                    cases({ sample: kind === 'count' ? Math.floor(n) : `${n}%` });
                  }}
                />
              </label>
              <label title="The same number always takes the same cases">
                Sample number <input type="number" min={0} value={saved.cases?.seed ?? 1} onChange={(e) => cases({ seed: Math.max(0, Math.floor(Number(e.target.value) || 0)) })} />
              </label>
            </>
          )}
        </div>
      </fieldset>
    </>
  );
}

const ENCODINGS = ['UTF-8', 'windows-1252', 'windows-1250', 'windows-1251', 'windows-1253', 'windows-1254', 'windows-1255', 'windows-1256', 'windows-1257', 'macintosh', 'shift_jis', 'euc-kr', 'gb18030', 'big5', 'UTF-16LE'];
const BETWEEN: [string, string][] = [['comma', 'Comma'], ['semicolon', 'Semicolon'], ['tab', 'Tab'], ['bar', 'Bar |']];

export function Settings({ info, saved, edit, formats, read }: Props & { formats: Format[]; read: (i: Partial<Saved['input']>) => void }) {
  const to = saved.output.format ?? '';
  const out = (o: Partial<Saved['output']>) => edit((s) => ({ ...s, output: { ...s.output, ...o } }));
  const choice = (c: Partial<NonNullable<Saved['choices']>>) => edit((s) => ({ ...s, choices: { ...s.choices, ...c } }));
  const c = saved.choices ?? {};
  const i = saved.input;
  const table = info.format === 'csv' || info.format === 'excel';
  const words = info.variables.filter((v) => v.text);
  const target = formats.find((f) => f.id === to);
  const statistics = target?.group === 'Statistics';
  const book = (key: 'code' | 'parent' | 'definition' | 'color', label: string) => (
    <Choice
      label={label}
      value={saved.codebook?.[key] ?? info.columns[key] ?? ''}
      set={(v) => edit((s) => ({ ...s, codebook: tidy({ ...s.codebook, [key]: v || undefined }) }))}
      options={[['', key === 'code' ? 'This is not a codebook' : 'None'], ...info.variables.map((v): [string, string] => [v.name, v.name])]}
    />
  );
  return (
    <>
      <fieldset>
        <legend>Reading {info.name}</legend>
        <div className="grid">
          <Choice label="Read this file as" value={i.format ?? ''} set={(v) => read({ format: v || undefined })} options={[['', i.format ? 'Find out' : `Found: ${info.noun}`], ...formats.map((f): [string, string] => [f.id, f.name])]} />
          {!table && info.format !== 'transcript' ? null : <Choice label="Letters look wrong?" value={i.encoding ?? ''} set={(v) => read({ encoding: v || undefined })} options={[['', 'Find the encoding'], ...ENCODINGS.map((e): [string, string] => [e, e])]} />}
          {['spss', 'stata', 'sas', 'sas7bdat', 'r'].includes(info.format) && <Choice label="Letters look wrong?" value={i.encoding ?? ''} set={(v) => read({ encoding: v || undefined })} options={[['', 'Use what the file says'], ...ENCODINGS.map((e): [string, string] => [e, e])]} />}
          {table && <Choice label="Rows above the data" value={String(i.header_rows ?? '')} set={(v) => read({ header_rows: v ? Number(v) : undefined })} options={[['', 'Find out'], ['1', '1: names'], ['2', '2: names and labels'], ['3', '3: names, labels and an ID row']]} />}
          {info.format === 'csv' && <Choice label="Columns are separated by" value={i.delimiter ?? ''} set={(v) => read({ delimiter: v || undefined })} options={[['', 'Find out'], ...BETWEEN]} />}
          {info.format === 'sas7bdat' && (
            <label className="check">
              <input type="checkbox" checked={i.catalog !== false} onChange={(e) => read({ catalog: e.target.checked ? undefined : false })} /> Use labels from a .sas7bcat beside the file
            </label>
          )}
        </div>
      </fieldset>
      {table && words.length > 0 && (to === 'qdc' || !info.columns.code) && (
        <fieldset>
          <legend>If this table is a codebook</legend>
          <div className="grid">
            {book('code', 'Column of code names')}
            {(saved.codebook?.code || info.columns.code) && (
              <>
                {book('parent', 'Column of parents')}
                {book('definition', 'Column of definitions')}
                {book('color', 'Column of colors')}
              </>
            )}
          </div>
        </fieldset>
      )}
      {target && (
        <fieldset>
          <legend>Writing {target.name}</legend>
          <div className="grid">
            {to === 'csv' && <Choice label="Separate columns with" value={saved.output.delimiter ?? ''} set={(v) => out({ delimiter: v || undefined })} options={[['', 'Comma'], ...BETWEEN.slice(1)]} />}
            {to === 'sas' && <Choice label="Version" value={String(saved.output.xpt_version ?? 8)} set={(v) => out({ xpt_version: v === '8' ? undefined : 5 })} options={[['8', '8: names up to 32 letters'], ['5', '5: names up to 8 letters']]} />}
            {['csv', 'excel', 'sas'].includes(to) && (
              <label className="check">
                <input type="checkbox" checked={saved.output.labels_file !== false} onChange={(e) => out({ labels_file: e.target.checked ? undefined : false })} />
                {to === 'excel' ? ' Put labels on a second sheet' : ' Put labels in a second file'}
              </label>
            )}
            {to === 'qdpx' && info.what === 'project' && (
              <label className="check">
                <input type="checkbox" checked={saved.output.outside_files === true} onChange={(e) => out({ outside_files: e.target.checked || undefined })} /> Copy files the project points to on this computer into the new file
              </label>
            )}
            {to === 'qdpx' && (
              <label className="check">
                <input type="checkbox" checked={saved.output.case_codes === true} onChange={(e) => out({ case_codes: e.target.checked || undefined })} /> For NVivo: write each case as a code too, so NVivo keeps its text
              </label>
            )}
            {to !== 'qdpx' && to !== 'qdc' && (
              <>
                {statistics && <Choice label="Names that do not fit" value={c.names ?? 'shorten'} set={(v) => choice({ names: v })} options={[['shorten', 'Shorten them'], ['stop', 'Stop, so I can rename them']]} />}
                <Choice label="Text that is too long" value={c.long_text ?? 'stop'} set={(v) => choice({ long_text: v })} options={[['stop', 'Stop and ask'], ['cut', 'Cut it']]} />
                {['stata', 'pstat', 'sas'].includes(to) && <Choice label="Text with value labels" value={c.text_value_labels ?? 'recode'} set={(v) => choice({ text_value_labels: v })} options={[['recode', 'Turn it into numbered codes'], ['drop', 'Keep the text, lose the labels']]} />}
                {['stata', 'sas'].includes(to) && <Choice label="Several missing codes" value={c.missing_codes ?? 'separate'} set={(v) => choice({ missing_codes: v })} options={[['separate', 'Keep them apart, as .a, .b'], ['merge', 'Make them one missing value']]} />}
              </>
            )}
          </div>
        </fieldset>
      )}
    </>
  );
}

export function Folder(props: { formats: Format[]; recent: string[]; saved: Saved; to: string; used: (id: string) => void; busy: (on: boolean) => void }) {
  const [dir, setDir] = useState('');
  const [to, setTo] = useState(props.to);
  const [found, setFound] = useState<{ files: string[]; out: string } | null>(null);
  const [out, setOut] = useState<string | null>(null);
  const [over, setOver] = useState(false);
  const [run, setRun] = useState(false);
  const [done, setDone] = useState<FolderDone | null>(null);
  const [wrong, setWrong] = useState('');
  useEffect(() => {
    if (!dir || !to) return;
    let live = true;
    setWrong('');
    setDone(null);
    call<{ files: string[]; out: string }>('folder_files', { path: dir, to }).then(
      (f) => live && setFound(f),
      (e) => live && setWrong(problem(e).message),
    );
    return () => {
      live = false;
    };
  }, [dir, to]);
  const n = found?.files.length ?? 0;
  const where = out ?? found?.out ?? '';
  const go = () => {
    setRun(true);
    setDone(null);
    setWrong('');
    props.busy(true);
    props.used(to);
    // The choices for the new format apply to every file. What was set for one open file does not, and neither does a
    // yes to copying the documents that one project names.
    const saved: Saved = { version: 1, input: { file: '' }, output: { ...(to === props.saved.output.format ? props.saved.output : {}), outside_files: undefined, file: where, format: to }, choices: props.saved.choices };
    call<FolderDone>('folder', { path: dir, saved, overwrite: over })
      .then(setDone, (e) => setWrong(problem(e).message))
      .finally(() => {
        setRun(false);
        props.busy(false);
      });
  };
  return (
    <>
      <div className="row">
        <span className="grow path">{dir || 'Convert every file in a folder the same way.'}</span>
        <button type="button" disabled={run} onClick={() => void pickFolder('Choose the folder to convert', dir).then((d) => d && setDir(d))}>
          Choose folder
        </button>
      </div>
      {dir && <FormatMenu label="New format for the folder" formats={props.formats.filter((f) => f.writes)} recent={props.recent} value={to} set={setTo} />}
      {found && (
        <>
          <p role="status">{n === 0 ? 'This folder has no files that can become this format.' : `${n === 1 ? '1 file' : `${n} files`}: ${found.files.slice(0, 6).join(', ')}${n > 6 ? ` and ${n - 6} more` : ''}`}</p>
          {n > 0 && (
            <>
              <div className="row">
                <span className="grow path">New files go in {where}</span>
                <button type="button" disabled={run} onClick={() => void pickFolder('Choose where the new files go', dir).then((d) => d && setOut(d))}>
                  Change
                </button>
              </div>
              <label className="check">
                <input type="checkbox" checked={over} onChange={(e) => setOver(e.target.checked)} /> Replace new files that are already there
              </label>
              {run ? (
                <Working what="Converting" />
              ) : (
                <button type="button" className="primary" onClick={go}>
                  Convert {n === 1 ? '1 file' : `${n} files`}
                </button>
              )}
            </>
          )}
        </>
      )}
      {wrong && (
        <p className="problem" role="alert">
          <Sign is="lost" /> {wrong}
        </p>
      )}
      {done && (
        <div className="result" role="status">
          <p>
            <strong>{done.stopped ? 'Stopped. ' : ''}{done.sentence}</strong>
          </p>
          <ul className="plain">
            {done.items.map((i) => (
              <li key={i.from}>
                {i.error ? (
                  <>
                    <Sign is="lost" /> <strong>{i.from}</strong> was not converted. {i.error}
                  </>
                ) : (
                  <Fold title={`${i.from} to ${i.to}`} note={i.sentence}>
                    <Findings list={i.findings ?? []} />
                  </Fold>
                )}
              </li>
            ))}
          </ul>
          <button type="button" onClick={() => void pickSave('Save the details', `${where}\\transfer details.txt`, 'txt', 'Text').then((p) => p && call('write_text', { path: p, text: done.report })).catch((e) => setWrong(problem(e).message))}>
            Save details
          </button>
        </div>
      )}
    </>
  );
}
