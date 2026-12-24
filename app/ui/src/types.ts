export interface Problem {
  kind: 'failed' | 'cancelled' | 'needs';
  choice: string | null;
  message: string;
  /** The file that could not be opened, when that is what went wrong. */
  unopened?: string;
}
export interface Format {
  id: string;
  name: string;
  noun: string;
  ext: string;
  exts: string[];
  group: string;
  writes: boolean;
}
export interface Variable {
  name: string;
  label: string;
  type: string;
  text: boolean;
  labels: [string, string][];
}
export interface Book {
  code?: string | null;
  parent?: string | null;
  definition?: string | null;
  color?: string | null;
}
export interface Opened {
  path: string;
  name: string;
  noun: string;
  format: string;
  what: 'table' | 'project' | 'codebook' | 'transcript';
  size: string;
  cases: number;
  targets: string[];
  sheets: string[];
  sheet: string | null;
  beside: string[];
  variables: Variable[];
  table_size: string;
  columns: Book;
}
export interface Finding {
  kind: 'kept' | 'changed' | 'lost';
  subject: string | null;
  what: string;
  count: number;
}
export interface Checked {
  sentence: string;
  findings: Finding[];
  code: number;
  questions: { choice: string; message: string }[];
}
export interface Done {
  name: string;
  beside: string[];
  sentence: string;
  findings: Finding[];
  code: number;
  report: string;
}
export interface Exists {
  exists: string[];
  offer: string;
}
export interface FolderDone {
  sentence: string;
  items: { from: string; to?: string; sentence?: string; findings?: Finding[]; error?: string }[];
  stopped: boolean;
  report: string;
}
export interface Input {
  file: string;
  more?: string[];
  format?: string;
  sheet?: string;
  encoding?: string;
  header_rows?: number;
  delimiter?: string;
  catalog?: boolean;
}
/** A saved transfer as it was read, with what the person should agree to before anything it names is opened. */
export interface Loaded {
  saved: Saved;
  asks: string[];
  /** It would copy documents that a project names on this computer. */
  documents: boolean;
}
/** A saved transfer, which is also everything the window has set (crates/transfer-engine/src/saved.rs). */
export interface Saved {
  version: 1;
  input: Input;
  output: { file: string; format?: string; delimiter?: string; xpt_version?: number; labels_file?: boolean; outside_files?: boolean; case_codes?: boolean };
  variables?: { keep?: string[]; drop?: string[]; rename?: Record<string, string> };
  cases?: { where?: string; sample?: number | string; seed?: number };
  codebook?: Book;
  choices?: { text_value_labels?: string; names?: string; long_text?: string; missing_codes?: string };
}
