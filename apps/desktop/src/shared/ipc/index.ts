import {
  commands,
  type CoachAction,
  type MemoryAction,
  type MemoryScope,
  type AppInfo,
  type EngineAction,
  type Source,
  type SearchInput,
  type WorkspaceAction,
  type LibraryAction,
} from "./generated";

export type { AppInfo, Source, LibraryAction, MemoryAction, MemoryScope };
export type {
  MemoryReply,
  CoachReply,
  CoachAction,
  EngineResult,
  MoveReport,
  ReviewPass,
  InputKind,
  LibraryReply,
  SearchInput,
  WorkspaceAction,
  WorkspaceView,
  WorkspaceReply,
} from "./generated";
export const getAppInfo = commands.get_app_info;

const session = crypto.randomUUID();
let turn = 0;
export function coachTurn(
  revision: string,
  account: string | null,
  library: string,
  branch: string | null,
) {
  const request = ++turn;
  return async (action: CoachAction) => {
    const reply = await commands.coach({
      session,
      request,
      revision,
      account,
      library,
      branch,
      english: document.documentElement.lang === "en",
      action,
    });
    if (
      reply.session !== session ||
      reply.request !== request ||
      reply.revision !== revision
    )
      throw new Error("Unmatched coach reply");
    return reply;
  };
}
export async function stockfish(
  revision: string,
  request: string,
  action: EngineAction,
) {
  const reply = await commands.stockfish({
    session,
    request,
    revision,
    action,
  });
  if (
    reply.request !== request ||
    reply.session !== session ||
    reply.revision !== revision
  )
    throw new Error("Unmatched engine reply");
  return reply.result;
}
export async function localLibrary(
  revision: string,
  source: Source | null,
  query: SearchInput,
  board: { revision: string; action: WorkspaceAction } | null = null,
  action: LibraryAction | null = null,
) {
  const request = crypto.randomUUID();
  const reply = await commands.local_library({
    session,
    request,
    revision,
    source,
    query,
    board,
    action,
  });
  if (reply.session !== session || reply.request !== request)
    throw new Error("Unmatched reply");
  return reply;
}

// Only the explicitly selected browser File is available. Preserve BOM and CRLF.
export async function selectedPgn(file: File): Promise<Source> {
  if (file.size > 4 * 1024 * 1024) throw new RangeError();
  const raw = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(
    await file.arrayBuffer(),
  );
  return { kind: "Pgn", label: file.name, raw };
}

export type { ModelAction, ModelReply } from "./generated";
export async function modelSettings(
  revision: string,
  action: import("./generated").ModelAction,
) {
  const request = crypto.randomUUID();
  const reply = await commands.model_settings({
    session,
    request,
    revision,
    action,
  });
  if (reply.session !== session || reply.request !== request)
    throw new Error("Unmatched model reply");
  return reply;
}

export async function memorySettings(
  revision: string,
  query: { scope: MemoryScope; phrase: string | null; offset: number },
  action: MemoryAction,
) {
  const request = crypto.randomUUID();
  const reply = await commands.memory_settings({
    session,
    request,
    revision,
    ...query,
    action,
  });
  if (reply.session !== session || reply.request !== request)
    throw new Error("Unmatched memory reply");
  return reply;
}
