"use client";

import { useCallback, useEffect, useRef, useState } from "react";

import type { Schemas } from "@/api/client";
import type { CoachApi } from "@/api/coach";
import { formatMonthDayOfDate } from "@/components/labels";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { DescriptionList } from "@/components/ui/DescriptionList";
import { EmptyState } from "@/components/ui/EmptyState";
import { SectionLoading } from "@/components/ui/Loading";
import { Notice } from "@/components/ui/Notice";
import { ResultMessage } from "@/components/ui/ResultMessage";

import { TimeOffNoticeForm } from "./TimeOffNoticeForm";

type TimeOffNotice = Schemas["CoachTimeOffNotice"];
type NoticeList = Schemas["CoachTimeOffNoticeList"];
type NoticeApi = Pick<
  CoachApi,
  | "listMyCoachTimeOffNotices"
  | "createMyCoachTimeOffNotice"
  | "updateMyCoachTimeOffNotice"
  | "withdrawMyCoachTimeOffNotice"
>;

type State =
  | { kind: "loading" }
  | { kind: "loaded"; list: NoticeList; serverNowMs: number }
  | { kind: "failed" };

/** 開いているフォーム。ongoing は開いた時点の「お休み中か」（開いている間は変えない）。 */
type FormView = { kind: "new" } | { kind: "edit"; notice: TimeOffNotice; ongoing: boolean };

const LOAD_FAILED = "休みの予告を読み込めませんでした。「もう一度読み込む」で読み直せます。";
const WITHDRAW_FAILED = "予告を取り消せませんでした。もう一度「取り消す」を押してください。";

const bySoonest = (a: TimeOffNotice, b: TimeOffNotice) => a.starts_at.localeCompare(b.starts_at);

/**
 * コーチの予約枠タブの「休みの予告」の欄（ストーリー coach-announces-time-off、ADR 0028）。
 * 一覧（始まりの早い順。API の順のまま）・空・新規と直すフォーム（TimeOffNoticeForm）・取り消し（確認なし）を欄の中だけで扱い、
 * 読み込みに失敗しても公開フォームなど同じタブの残りには影響しない。
 * 「お休み中」は、応答の Date から出したサーバーの今（読み込んだ時点の serverNowMs。応答の clockOffsetMs で端末の時計を直したもの）と starts_at の前後で決める（端末の時計・日本時間の日付を自前で数えない）。
 */
export function TimeOffNoticeSection({ api }: { api: NoticeApi }) {
  const [state, setState] = useState<State>({ kind: "loading" });
  const [form, setForm] = useState<FormView | null>(null);
  const [result, setResult] = useState<string | null>(null);
  // 終わった予告（409 time_off_notice_ended）の知らせ。読み直しで行もフォームも消えるので、行の外（欄の頭）に出す
  const [sectionFailure, setSectionFailure] = useState<string | null>(null);
  const [withdrawFailure, setWithdrawFailure] = useState<{ id: string; message: string } | null>(null);
  const [withdrawing, setWithdrawing] = useState<string | null>(null);
  const alive = useRef(true);

  // 読んだ結果を状態にする。行は出したまま読み直すとき、読めなかったら今の行を残す（読み込み中だけ失敗にする）
  const apply = useCallback((response: Awaited<ReturnType<NoticeApi["listMyCoachTimeOffNotices"]>>) => {
    if (!alive.current) return;
    if (response.ok)
      setState({ kind: "loaded", list: response.data, serverNowMs: Date.now() + (response.clockOffsetMs ?? 0) });
    else setState((current) => (current.kind === "loading" ? { kind: "failed" } : current));
  }, []);

  // 保存・取り消しのあとと、409 のあとの読み直し
  const refresh = useCallback(() => api.listMyCoachTimeOffNotices().then(apply), [api, apply]);

  useEffect(() => {
    alive.current = true;
    void api.listMyCoachTimeOffNotices().then(apply);
    return () => {
      alive.current = false;
    };
  }, [api, apply]);

  function reload() {
    setState({ kind: "loading" });
    void refresh();
  }

  function merge(update: (notices: TimeOffNotice[]) => TimeOffNotice[]) {
    setState((current) =>
      current.kind === "loaded"
        ? { ...current, list: { ...current.list, notices: update(current.list.notices).sort(bySoonest) } }
        : current,
    );
  }

  // 直すフォームで予告が終わっていた（ended）: 読み直しで予告が一覧から消えるので、知らせを欄の頭に移してフォームを閉じる
  function onStale(code: string, message: string) {
    if (code === "time_off_notice_ended") {
      setSectionFailure(message);
      setForm(null);
    }
    void refresh();
  }

  function onSaved(saved: TimeOffNotice, message: string) {
    merge((notices) => [...notices.filter((n) => n.notice_id !== saved.notice_id), saved]);
    setForm(null);
    setResult(message);
    void refresh();
  }

  async function onWithdraw(notice: TimeOffNotice) {
    if (withdrawing) return;
    setWithdrawing(notice.notice_id);
    setResult(null);
    setSectionFailure(null);
    setWithdrawFailure(null);
    const response = await api.withdrawMyCoachTimeOffNotice(notice.notice_id);
    setWithdrawing(null);
    if (response.ok) {
      merge((notices) => notices.filter((n) => n.notice_id !== notice.notice_id));
      setResult("予告を取り消しました。");
      void refresh();
      return;
    }
    if (response.code === "time_off_notice_ended") {
      setSectionFailure(response.message);
      void refresh();
      return;
    }
    setWithdrawFailure({ id: notice.notice_id, message: WITHDRAW_FAILED });
  }

  const loaded = state.kind === "loaded" ? state : null;
  const isOngoing = (notice: TimeOffNotice) =>
    loaded !== null && loaded.serverNowMs >= Date.parse(notice.starts_at);

  return (
    <section aria-label="休みの予告" className="max-w-3xl space-y-4">
      <h3 className="text-lg font-bold">休みの予告</h3>
      <p className="text-sm">
        休む期間を前もって残すと、生徒がコーチの紹介で見られます。すでに入っている予約と公開済みの枠は変わりません。
      </p>
      {state.kind === "loading" && <SectionLoading message="休みの予告を読み込んでいます…" />}
      {state.kind === "failed" && (
        <div className="space-y-2">
          <Notice status="danger" message={LOAD_FAILED} />
          <Button variant="text" onClick={() => reload()}>
            もう一度読み込む
          </Button>
        </div>
      )}
      {loaded && (
        <>
          <ResultMessage result={result ? { ok: true, message: result } : null} />
          {sectionFailure && <Notice status="danger" message={sectionFailure} />}
          {loaded.list.notices.length === 0 && form === null && (
            <EmptyState
              variant="section"
              message="まだ休みの予告はありません。休む予定があれば、期間を入れて残せます。"
              action={{
                label: "休みを予告する",
                onClick: () => {
                  setResult(null);
                  setSectionFailure(null);
                  setForm({ kind: "new" });
                },
              }}
            />
          )}
          {loaded.list.notices.map((notice) =>
            form?.kind === "edit" && form.notice.notice_id === notice.notice_id ? (
              <TimeOffNoticeForm
                key={notice.notice_id}
                api={api}
                notice={form.notice}
                ongoing={form.ongoing}
                limits={loaded.list}
                onSaved={onSaved}
                onStale={onStale}
                onCancel={() => setForm(null)}
              />
            ) : (
              <Card key={notice.notice_id}>
                {isOngoing(notice) && <p className="font-bold">お休み中</p>}
                <DescriptionList
                  label="休みの予告"
                  items={[
                    {
                      term: "期間",
                      value: `${formatMonthDayOfDate(notice.starts_on)}〜${formatMonthDayOfDate(notice.ends_on)}`,
                    },
                    { term: "戻る日", value: formatMonthDayOfDate(notice.returns_on) },
                    { term: "ひとこと", value: notice.message },
                  ]}
                />
                <div className="flex flex-col gap-2 min-[600px]:flex-row">
                  <Button
                    variant="secondary"
                    onClick={() => {
                      setResult(null);
                      setSectionFailure(null);
                      setWithdrawFailure(null);
                      setForm({ kind: "edit", notice, ongoing: isOngoing(notice) });
                    }}
                  >
                    期間を直す
                  </Button>
                  <Button
                    variant="secondary"
                    loading={withdrawing === notice.notice_id}
                    onClick={() => void onWithdraw(notice)}
                  >
                    取り消す
                  </Button>
                </div>
                {withdrawFailure?.id === notice.notice_id && <Notice status="danger" message={withdrawFailure.message} />}
              </Card>
            ),
          )}
          {form?.kind === "new" && (
            <TimeOffNoticeForm
              api={api}
              ongoing={false}
              limits={loaded.list}
              onSaved={onSaved}
              onStale={onStale}
              onCancel={() => setForm(null)}
            />
          )}
          {loaded.list.notices.length > 0 && form?.kind !== "new" && (
            <div>
              <Button
                variant="secondary"
                onClick={() => {
                  setResult(null);
                  setSectionFailure(null);
                  setForm({ kind: "new" });
                }}
              >
                休みを予告する
              </Button>
            </div>
          )}
        </>
      )}
    </section>
  );
}
