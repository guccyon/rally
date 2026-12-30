"use client";

import { useCallback, useEffect, useRef, useState } from "react";

import type { Schemas } from "@/api/client";
import type { CoachApi } from "@/api/coach";
import { Badge } from "@/components/ui/Badge";
import { ResultMessage } from "@/components/ui/ResultMessage";
import { formatDateTime, knownStamp } from "@/components/labels";

import { MessageThreadView } from "./MessageThreadView";
import { UNKNOWN_NAME } from "./studentNames";

type MessageThread = Schemas["MessageThread"];

type ChatApi = Pick<
  CoachApi,
  | "listMessageThreads"
  | "listMyCoachBookings"
  | "listMessages"
  | "sendMessage"
  | "markMessageThreadRead"
  | "listMyCoachVideos"
  | "returnVideoReview"
  | "listMyReplyPhrases"
>;

type ListState =
  | { kind: "loading" }
  | { kind: "loaded"; threads: MessageThread[] }
  | { kind: "failed"; message: string };

/**
 * スレッドの一覧に出す最後のメッセージの短い文。添削の依頼と返却は種類から言い換え、スタンプは絵柄と言葉で出す。
 * 知らない種類と知らないスタンプは `body` のまま。
 */
function lastMessagePreview(message: Schemas["Message"]) {
  const stamp = message.kind === "stamp" ? knownStamp(message.stamp_id) : undefined;
  if (stamp) return `スタンプ: ${stamp.emoji} ${stamp.label}`;
  switch (message.kind) {
    case "video_review_request":
      return "動画の添削の依頼が届きました";
    case "video_review_returned":
      return "添削を返しました";
    default:
      return message.body;
  }
}

/**
 * コーチのチャット。開いたときに自分が当事者のスレッドの一覧（listMessageThreads。API の順＝未返信を上に、その次に最後の出来事の
 * 新しい順。並べ替えない）を、生徒の名前と未返信の印（`unanswered`）と未読の数と最後のメッセージとともに出し、選んだスレッドのメッセージと送信の欄（MessageThreadView）を開く。選んだスレッドは、会話を読み終えた後に欄の下端まで画面を送る。
 * `initialThreadId`（対応待ちから移ったときのスレッド）があれば、そのスレッドを選んだ状態で開く。
 */
export function CoachChat({ api, initialThreadId }: { api: ChatApi; initialThreadId?: string }) {
  const [list, setList] = useState<ListState>({ kind: "loading" });
  const [selectedId, setSelectedId] = useState<string | null>(initialThreadId ?? null);

  const threadViewRef = useRef<HTMLDivElement>(null);

  const fetchThreads = useCallback(async (): Promise<ListState> => {
    const threads = await api.listMessageThreads();
    if (!threads.ok) return { kind: "failed", message: threads.message };
    return { kind: "loaded", threads: threads.data.threads };
  }, [api]);

  // 開いたときの読み込み。初期の状態が loading なので、ここでは結果だけを入れる。
  useEffect(() => {
    let active = true;
    void fetchThreads().then((next) => {
      if (active) setList(next);
    });
    return () => {
      active = false;
    };
  }, [fetchThreads]);

  const reloadThreads = useCallback(async () => {
    const next = await fetchThreads();
    // 取り直しに失敗したときは、今の一覧を残す（開いているスレッドを閉じない）。
    if (next.kind === "loaded") setList(next);
  }, [fetchThreads]);

  // 既読にしたスレッド（unread_count が 0）を一覧に反映する。
  const onRead = useCallback((thread: MessageThread) => {
    setList((current) =>
      current.kind === "loaded"
        ? {
            ...current,
            threads: current.threads.map((item) =>
              item.thread_id === thread.thread_id ? { ...item, unread_count: thread.unread_count } : item,
            ),
          }
        : current,
    );
  }, []);

  // スレッドを選んだら、そのスレッドの会話を読み終えた後（読めなかった表示が出た後も）に、選んだスレッドの欄の下端まで送って送信の欄を見える位置に入れる。
  // 読む前に送ると、あとから会話が伸びて送信の欄が画面の外に残る。取り直し・送信のあとは送り直さない。
  const onThreadLoaded = useCallback(() => {
    threadViewRef.current?.scrollIntoView?.({ block: "end" });
  }, []);

  if (list.kind === "loading") return <p className="text-sm text-text-muted">読み込み中…</p>;
  if (list.kind === "failed") return <ResultMessage result={{ ok: false, message: list.message }} />;
  if (list.threads.length === 0) {
    return (
      <p className="text-sm">
        まだチャットはありません。生徒の予約が確定すると、その生徒とのチャットがここに出ます。
      </p>
    );
  }

  const nameOf = (thread: MessageThread) => thread.student_display_name ?? UNKNOWN_NAME;
  const selected = list.threads.find((thread) => thread.thread_id === selectedId) ?? null;

  return (
    <div className="space-y-4">
      <p className="text-sm">
        担当している生徒とのチャットです。生徒を選ぶと、やりとりを読んで返信できます。動画の添削の依頼もここから返せます。
      </p>
      <ul aria-label="生徒とのチャット" className="divide-y rounded-md border">
        {list.threads.map((thread) => {
          const last = thread.last_message;
          const isSelected = thread.thread_id === selectedId;
          return (
            <li key={thread.thread_id}>
              <button
                type="button"
                aria-pressed={isSelected}
                onClick={() => setSelectedId(thread.thread_id)}
                className={`block w-full px-3 py-2 text-left text-sm ${isSelected ? "bg-primary-container" : ""}`}
              >
                <span className="font-semibold">{nameOf(thread)}</span>
                {thread.unanswered && (
                  <span className="ml-2 inline-flex items-center gap-1 text-xs font-bold text-danger">
                    <Badge />
                    未返信
                  </span>
                )}
                {thread.unread_count > 0 && (
                  <span className="ml-2 rounded-sm bg-danger px-2 text-xs text-on-primary">
                    未読 {thread.unread_count} 件
                  </span>
                )}
                <span className="block truncate text-text-muted">
                  {last ? lastMessagePreview(last) : "まだメッセージはありません"}
                </span>
                {last && (
                  <span className="block text-xs text-text-muted">{formatDateTime(last.sent_at)}</span>
                )}
              </button>
            </li>
          );
        })}
      </ul>
      {selected && (
        <div ref={threadViewRef} className="scroll-mt-2">
          <MessageThreadView
            key={selected.thread_id}
            api={api}
            threadId={selected.thread_id}
            studentName={nameOf(selected)}
            onRead={onRead}
            onChanged={reloadThreads}
            onLoaded={onThreadLoaded}
          />
        </div>
      )}
    </div>
  );
}
