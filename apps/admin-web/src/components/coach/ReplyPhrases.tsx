"use client";

import { useEffect, useState } from "react";

import type { Schemas } from "@/api/client";
import type { CoachApi } from "@/api/coach";
import { Button } from "@/components/ui/Button";
import { EmptyState } from "@/components/ui/EmptyState";
import { SectionLoading } from "@/components/ui/Loading";
import { Notice } from "@/components/ui/Notice";
import { ListRow } from "@/components/ui/ListRow";
import { ResultMessage } from "@/components/ui/ResultMessage";

import { ReplyPhraseForm } from "./ReplyPhraseForm";

type Phrase = Schemas["CoachReplyPhrase"];
type PhraseApi = Pick<
  CoachApi,
  "listMyReplyPhrases" | "createMyReplyPhrase" | "updateMyReplyPhrase" | "deleteMyReplyPhrase"
>;

type State =
  | { kind: "loading" }
  | { kind: "loaded"; phrases: Phrase[]; max: number }
  | { kind: "failed" };

type View = { kind: "list" } | { kind: "form"; phrase?: Phrase };

/** 一覧の行に出す本文の先頭（2 行まで・100 字まで。コードポイントで数える）。 */
const EXCERPT_LIMIT = 100;

function excerptOf(body: string): string {
  const text = body.split("\n").slice(0, 2).join(" ");
  const chars = Array.from(text);
  return chars.length > EXCERPT_LIMIT ? `${chars.slice(0, EXCERPT_LIMIT).join("")}…` : text;
}

function PhraseList({
  api,
  result,
  onAdd,
  onOpen,
  onLoaded,
}: {
  api: PhraseApi;
  result: string | null;
  onAdd: () => void;
  onOpen: (phrase: Phrase) => void;
  onLoaded: (max: number) => void;
}) {
  const [state, setState] = useState<State>({ kind: "loading" });

  // 一覧に戻るたびに読み直す（別の画面の直しを含む最新を、直す画面の版にするため）
  useEffect(() => {
    let active = true;
    void api.listMyReplyPhrases().then((response) => {
      if (!active) return;
      if (response.ok) {
        onLoaded(response.data.max_phrases);
        setState({ kind: "loaded", phrases: response.data.phrases, max: response.data.max_phrases });
      } else setState({ kind: "failed" });
    });
    return () => {
      active = false;
    };
  }, [api, onLoaded]);

  return (
    <div className="space-y-4">
      <p className="text-sm">返信でよく使う文を、自分用に残せます。生徒には見えません。</p>
      {state.kind === "loaded" && (
        <div>
          <Button variant="secondary" onClick={onAdd}>
            追加する
          </Button>
        </div>
      )}
      <ResultMessage result={result ? { ok: true, message: result } : null} />
      {state.kind === "loading" && <SectionLoading message="定型文を読み込んでいます…" />}
      {state.kind === "failed" && (
        <Notice
          status="danger"
          message="定型文を読み込めませんでした。タブを開き直すと、もう一度読み込めます。"
        />
      )}
      {state.kind === "loaded" && state.phrases.length === 0 && (
        <EmptyState
          variant="section"
          message="まだ定型文はありません。お礼や持ち物の案内など、よく送る文を残しておくと、返信のときに呼び出せます。"
        />
      )}
      {state.kind === "loaded" && state.phrases.length > 0 && (
        <>
          <p className="text-sm text-text-muted">{state.phrases.length} 件</p>
          <div className="border-t">
            {state.phrases.map((phrase) => (
              <ListRow
                key={phrase.phrase_id}
                title={phrase.title}
                subtitle={excerptOf(phrase.body)}
                onClick={() => onOpen(phrase)}
              />
            ))}
          </div>
        </>
      )}
    </div>
  );
}

/**
 * コーチのタブ「定型文」（ADR 0022）。一覧（画面 S1。新しい順は API の順のまま）から、追加・直す・消す（ReplyPhraseForm。画面 S2）へ移る。
 * 追加・直す・消すが済むと一覧へ戻り、読み直して結果の 1 行を出す。「やめる」は確認なしで戻る。
 */
export function ReplyPhrases({ api }: { api: PhraseApi }) {
  const [view, setView] = useState<View>({ kind: "list" });
  const [result, setResult] = useState<string | null>(null);
  const [max, setMax] = useState(30);

  if (view.kind === "form") {
    return (
      <ReplyPhraseForm
        api={api}
        phrase={view.phrase}
        maxPhrases={max}
        onDone={(message) => {
          setResult(message);
          setView({ kind: "list" });
        }}
        onCancel={() => {
          setResult(null);
          setView({ kind: "list" });
        }}
      />
    );
  }
  return (
    <PhraseList
      api={api}
      result={result}
      onLoaded={setMax}
      onAdd={() => {
        setResult(null);
        setView({ kind: "form" });
      }}
      onOpen={(phrase) => {
        setResult(null);
        setView({ kind: "form", phrase });
      }}
    />
  );
}
