import { invoke, convertFileSrc, Channel } from "@tauri-apps/api/core";

export type Rect = [number, number, number, number];
export type Pt = [number, number];

export interface PageMeta { w: number; h: number; rot: number; label: string; rev: number }
export interface DocInfo {
  id: number; name: string; path: string | null; pages: PageMeta[];
  can_undo: boolean; can_redo: boolean; undo_label: string | null; redo_label: string | null;
  dirty: boolean; view_rot: number; version: string; was_encrypted: boolean; file_size: number;
}
export interface PageText { chars: string[]; boxes: number[] }
export interface SearchHit { page: number; start: number; end: number; rects: Rect[]; context: string }

export interface TextStyle {
  family: string; size: number; bold: boolean; italic: boolean; color: string;
  align: "left" | "center" | "right"; line_height: number; underline: boolean;
}
export interface StampModel {
  kind: "standard" | "dynamic" | "seal" | "image" | "drawn" | "typed"; text: string; sub: string; color: string;
  image?: string | null; paths: Pt[][]; stroke: number; style?: TextStyle | null; shape: string; white_to_alpha: boolean;
}
export interface MeasureModel { from_value: number; from_unit: string; to_value: number; to_unit: string; precision: number; label: string; value: string }
export interface AnnotModel {
  kind: string; rect: Rect; rects: Rect[]; paths: Pt[][]; points: Pt[];
  color: string; fill: string | null; opacity: number; width: number; dash: boolean;
  contents: string; author: string; text: string; style: TextStyle | null; variant: string;
  start_arrow: string; end_arrow: string; stamp: StampModel | null; measure: MeasureModel | null;
  uri: string | null; dest_page: number | null; border: boolean; file_path: string | null; file_name: string | null;
}
export interface AnnotInfo { id: string; subtype: string; model: AnnotModel; editable: boolean; modified: string; hidden: boolean }
export interface AnnotPatch { dx?: number; dy?: number; rect?: Rect; points?: Pt[]; model?: AnnotModel }
export interface ObjModel {
  kind: "text" | "image"; rect: Rect; text: string; style: TextStyle; opacity: number;
  image?: string | null; fill?: string | null; border?: string | null; border_width: number;
}
export interface ObjInfo { id: string; model: ObjModel }
export interface LinkInfo { rect: Rect; page: number | null; top: number | null; uri: string | null }
export interface OutlineItem { title: string; page: number | null; top: number | null; children: OutlineItem[]; open?: boolean }
export interface LabelRange { start: number; style: string; prefix: string; first: number }
export interface FontFamily { name: string; local: string | null; bold: boolean; italic: boolean }
export interface DecoParams {
  kind: "watermark" | "background" | "header" | "pagenum" | "bates"; range: string; subset: string;
  text: string; style: TextStyle; image?: string | null; image_scale: number; fill?: string | null;
  opacity: number; rotation: number; behind: boolean; position: string; offset_x: number; offset_y: number;
  margin: [number, number, number, number]; hf: string[]; num_format: string; num_style: string; start: number;
  prefix: string; suffix: string; digits: number; file_name: string; text_scale: number;
}
export interface DecoInfo { id: string; kind: string; params: DecoParams; pages: number[] }
export interface AttachmentInfo { name: string; size: number; source: string; page: number | null }
export interface CompressOpts { images: boolean; max_dim: number; quality: number; remove_metadata: boolean; object_streams: boolean }
export interface CompressResult { before: number; after: number; images: number; path: string }
export interface DocProps {
  title: string; author: string; subject: string; keywords: string; creator: string; producer: string;
  created: string; modified: string; version: string; pages: number; size: number; path: string | null; page_size: [number, number];
}
export type ClaudeEvent =
  | { type: "status"; message: string }
  | { type: "delta"; text: string }
  | { type: "done"; input_tokens: number; output_tokens: number; stop_reason: string }
  | { type: "error"; message: string };

export function pageUrl(doc: number, page: number, scale: number, rev: number, annots: boolean) {
  return convertFileSrc(`${doc}_${page}_${Math.round(scale * 1000)}_${rev}_${annots ? 1 : 0}`, "pdfpage");
}

const call = <T>(cmd: string, args?: Record<string, unknown>) => invoke<T>(cmd, args);

export const api = {
  startupFiles: () => call<string[]>("startup_files"),
  appVersion: () => call<string>("app_version"),
  open: (path: string, password?: string) => call<DocInfo>("open_document", { path, password: password ?? null }),
  newDoc: (width: number, height: number, count = 1) => call<DocInfo>("new_document", { width, height, count }),
  fromImages: (paths: string[]) => call<DocInfo>("create_from_images", { paths }),
  close: (id: number) => call<void>("close_document", { id }),
  info: (id: number) => call<DocInfo>("doc_info", { id }),
  save: (id: number, path?: string | null, version?: string | null) => call<DocInfo>("save_document", { id, path: path ?? null, version: version ?? null }),
  undo: (id: number) => call<DocInfo>("undo", { id }),
  redo: (id: number) => call<DocInfo>("redo", { id }),
  setViewRotation: (id: number, rot: number) => call<DocInfo>("set_view_rotation", { id, rot }),
  props: (id: number) => call<DocProps>("doc_properties", { id }),
  pageText: (id: number, page: number) => call<PageText>("page_text", { id, page }),
  search: (id: number, query: string, caseSensitive: boolean, wholeWord: boolean, from: number, to: number) =>
    call<SearchHit[]>("search_text", { id, query, caseSensitive, wholeWord, from, to }),
  textInRects: (id: number, page: number, rects: Rect[]) => call<string>("text_in_rects", { id, page, rects }),
  pagesText: (id: number, pages: number[], markers = true) => call<string>("pages_text", { id, pages, markers }),
  annots: (id: number, page: number) => call<AnnotInfo[]>("page_annots", { id, page }),
  createAnnot: (id: number, page: number, model: AnnotModel) => call<{ info: DocInfo; id: string }>("create_annot", { id, page, model }),
  updateAnnot: (id: number, page: number, annotId: string, patch: AnnotPatch) => call<DocInfo>("update_annot", { id, page, annotId, patch }),
  deleteAnnots: (id: number, page: number, ids: string[]) => call<DocInfo>("delete_annots", { id, page, ids }),
  eraseInk: (id: number, page: number, points: Pt[], radius: number) => call<DocInfo>("erase_ink", { id, page, points, radius }),
  generateMemos: (id: number, range: string, kinds: string[], author: string) => call<{ info: DocInfo; count: number }>("generate_memos", { id, range, kinds, author }),
  objects: (id: number, page: number) => call<ObjInfo[]>("page_objects", { id, page }),
  addObject: (id: number, page: number, model: ObjModel) => call<{ info: DocInfo; id: string }>("add_object", { id, page, model }),
  updateObject: (id: number, page: number, objId: string, o: { rect?: Rect | null; dx?: number; dy?: number; model?: ObjModel | null }) =>
    call<DocInfo>("update_object", { id, page, objId, rect: o.rect ?? null, dx: o.dx ?? 0, dy: o.dy ?? 0, model: o.model ?? null }),
  deleteObject: (id: number, page: number, objId: string) => call<DocInfo>("delete_object", { id, page, objId }),
  links: (id: number, page: number) => call<LinkInfo[]>("page_links", { id, page }),
  outline: (id: number) => call<OutlineItem[]>("get_outline", { id }),
  setOutline: (id: number, items: OutlineItem[]) => call<DocInfo>("set_outline", { id, items }),
  autoOutline: (id: number) => call<OutlineItem[]>("auto_outline", { id }),
  rotatePages: (id: number, pages: number[], delta: number) => call<DocInfo>("rotate_pages", { id, pages, delta }),
  deletePages: (id: number, pages: number[]) => call<DocInfo>("delete_pages", { id, pages }),
  movePages: (id: number, pages: number[], to: number) => call<DocInfo>("move_pages", { id, pages, to }),
  insertBlank: (id: number, at: number, width: number, height: number, count: number) => call<DocInfo>("insert_blank", { id, at, width, height, count }),
  insertPdf: (id: number, path: string, ranges: string, at: number) => call<DocInfo>("insert_pdf", { id, path, ranges, at }),
  replacePages: (id: number, pages: number[], path: string, srcRanges: string) => call<DocInfo>("replace_pages", { id, pages, path, srcRanges }),
  extractPages: (id: number, pages: number[], deleteAfter: boolean) => call<DocInfo>("extract_pages", { id, pages, deleteAfter }),
  splitDocument: (id: number, req: { mode: string; value: string; out_dir: string; base_name: string }) => call<string[]>("split_document", { id, req }),
  splitPageRegions: (id: number, pages: number[], vertical: number[], horizontal: number[]) => call<DocInfo>("split_page_regions", { id, pages, vertical, horizontal }),
  cropPages: (id: number, pages: number[], margins: Rect | null, rect: Rect | null) => call<DocInfo>("crop_pages", { id, pages, margins, rect }),
  resizePages: (id: number, pages: number[], width: number, height: number, mode: string) => call<DocInfo>("resize_pages", { id, pages, width, height, mode }),
  getLabels: (id: number) => call<LabelRange[]>("get_page_labels", { id }),
  setLabels: (id: number, ranges: LabelRange[]) => call<DocInfo>("set_page_labels", { id, ranges }),
  getBoxes: (id: number, page: number) => call<Record<string, Rect>>("get_page_boxes", { id, page }),
  setBox: (id: number, pages: number[], which: string, margins: Rect) => call<DocInfo>("set_page_box", { id, pages, which, margins }),
  merge: (items: { path: string; ranges: string }[], bookmarks: boolean, outPath: string | null) => call<DocInfo>("merge_files", { items, bookmarks, outPath }),
  compressFiles: (paths: string[], opts: CompressOpts, outDir: string | null, suffix: string) => call<CompressResult[]>("compress_files", { paths, opts, outDir, suffix }),
  compressOpen: (id: number, opts: CompressOpts, outPath: string) => call<CompressResult>("compress_open_document", { id, opts, outPath }),
  addDeco: (id: number, params: DecoParams) => call<DocInfo>("add_decoration", { id, params }),
  listDecos: (id: number) => call<DecoInfo[]>("list_decorations", { id }),
  removeDecos: (id: number, ids: string[], kind: string | null) => call<DocInfo>("remove_decorations", { id, ids, kind }),
  updateDeco: (id: number, decoId: string, params: DecoParams) => call<DocInfo>("update_decoration", { id, decoId, params }),
  fonts: () => call<FontFamily[]>("list_fonts"),
  copyRegion: (id: number, page: number, rect: Rect, dpi: number) => call<void>("copy_region", { id, page, rect, dpi }),
  saveRegion: (id: number, page: number, rect: Rect, dpi: number, path: string) => call<void>("save_region", { id, page, rect, dpi, path }),
  exportImages: (id: number, pages: number[], format: string, dpi: number, outDir: string) => call<string[]>("export_images", { id, pages, format, dpi, outDir }),
  exportText: (id: number, pages: number[], path: string) => call<void>("export_text", { id, pages, path }),
  attachments: (id: number) => call<AttachmentInfo[]>("list_attachments", { id }),
  saveAttachment: (id: number, source: string, name: string, path: string) => call<void>("save_attachment", { id, source, name, path }),
  attachmentTemp: (id: number, source: string, name: string) => call<string>("extract_attachment_temp", { id, source, name }),
  printPrepare: (id: number, pages: number[], dpi: number, annots = true) => call<string[]>("print_prepare", { id, pages, dpi, annots }),
  printNative: (id: number, opts: { pages: number[]; fit: string; auto_rotate: boolean; annots: boolean }, onProgress: (p: [number, number]) => void) => {
    const ch = new Channel<[number, number]>();
    ch.onmessage = onProgress;
    return call<string>("print_native", { id, opts, onProgress: ch });
  },
  imageSize: (path: string) => call<[number, number]>("image_size", { path }),
  getSettings: () => call<Record<string, unknown>>("get_settings"),
  setSettings: (value: unknown) => call<void>("set_settings", { value }),
  setApiKey: (key: string) => call<void>("set_api_key", { key }),
  hasApiKey: () => call<boolean>("has_api_key"),
  deleteApiKey: () => call<void>("delete_api_key"),
  storeAsset: (path: string) => call<string>("store_asset", { path }),
  writeText: (path: string, text: string) => call<void>("write_text_file", { path, text }),
  claudeTest: (model: string) => call<string>("claude_test", { model }),
  claudeCancel: (reqId: string) => call<void>("claude_cancel", { reqId }),
  claudePrepareWeb: (req: Record<string, unknown>) => call<{ prompt: string; pdf_path: string | null; chars: number }>("claude_prepare_web", { req }),
  clipboardSetText: (text: string) => call<void>("clipboard_set_text", { text }),
  clipboardGetText: () => call<string>("clipboard_get_text"),
  claudeViewSet: (visible: boolean, x: number, y: number, w: number, h: number) => call<void>("claude_view_set", { visible, x, y, w, h }),
  claudeViewNewChat: () => call<void>("claude_view_new_chat"),
  claudeViewFocus: () => call<void>("claude_view_focus"),
  claudeViewReload: () => call<void>("claude_view_reload"),
  claudeViewOpenExternal: () => call<void>("claude_view_open_external"),
  claudeRun: (req: Record<string, unknown>, onEvent: (e: ClaudeEvent) => void) => {
    const ch = new Channel<ClaudeEvent>();
    ch.onmessage = onEvent;
    return call<void>("claude_run", { req, onEvent: ch });
  },
};

export function errMsg(e: unknown): string {
  if (typeof e === "string") return e;
  if (e && typeof e === "object" && "message" in e) return String((e as { message: unknown }).message);
  return String(e);
}
