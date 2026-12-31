"use client";

import { useEffect, useMemo, useState } from "react";

import type { Schemas } from "@/api/client";
import type { CoachApi } from "@/api/coach";
import { formatDateTime } from "@/components/labels";
import { ResultMessage } from "@/components/ui/ResultMessage";
import { Select } from "@/components/ui/Select";
import { TextField } from "@/components/ui/TextField";

import { StudentNote } from "./StudentNote";
import { UNKNOWN_NAME } from "./studentNames";

type Filter = "all" | "with" | "without";

type State =
  | { kind: "loading" }
  | { kind: "loaded"; students: Schemas["CoachStudentNoteSummary"][] }
  | { kind: "failed" };

/** 一覧の行に出すメモの冒頭。API の excerpt は省略記号を持たない（100 字を超えるときの「…」は画面の表示）。 */
const EXCERPT_LIMIT = 100;

function excerptOf(text: string): string {
  const chars = Array.from(text);
  return chars.length > EXCERPT_LIMIT
    ? `${chars.slice(0, EXCERPT_LIMIT).join("")}…`
    : text;
}

function StudentList({
  api,
  nameQuery,
  onNameQueryChange,
  onOpen,
}: {
  api: Pick<CoachApi, "listMyStudentNotes">;
  nameQuery: string;
  onNameQueryChange: (value: string) => void;
  onOpen: (studentId: string) => void;
}) {
  const [filter, setFilter] = useState<Filter>("all");
  const [state, setState] = useState<State>({ kind: "loading" });

  useEffect(() => {
    let active = true;
    void api
      .listMyStudentNotes(filter === "all" ? undefined : { note: filter })
      .then((response) => {
        if (!active) return;
        setState(
          response.ok
            ? { kind: "loaded", students: response.data.students }
            : { kind: "failed" },
        );
      });
    return () => {
      active = false;
    };
  }, [api, filter]);

  // 名前の絞りは API の結果に手元でかける（入力のたびに API は呼ばない）。名前を引けない生徒は語があると残らない
  const visible = useMemo(() => {
    if (state.kind !== "loaded") return [];
    const word = nameQuery.trim().toLowerCase();
    if (word === "") return state.students;
    return state.students.filter((student) =>
      (student.student_display_name ?? "").toLowerCase().includes(word),
    );
  }, [state, nameQuery]);

  function changeFilter(next: Filter) {
    setState({ kind: "loading" });
    setFilter(next);
  }

  return (
    <div className="space-y-4">
      <p className="text-sm">
        自分だけが見られるメモです。生徒には表示されません。
      </p>
      <Select
        label="表示する生徒"
        value={filter}
        onChange={(event) => changeFilter(event.target.value as Filter)}
      >
        <option value="all">すべて</option>
        <option value="with">メモあり</option>
        <option value="without">メモなし</option>
      </Select>
      <TextField
        label="名前で探す"
        type="search"
        maxLength={50}
        autoComplete="off"
        placeholder="名前の一部を入れてください"
        className="max-w-[20em]"
        value={nameQuery}
        onChange={(event) => onNameQueryChange(event.target.value)}
      />
      {state.kind === "loading" && (
        <p className="text-sm text-text-muted">生徒のメモを読み込んでいます…</p>
      )}
      {state.kind === "failed" && (
        <ResultMessage
          result={{
            ok: false,
            message:
              "生徒のメモを読み込めませんでした。もう一度開いてください。",
          }}
        />
      )}
      {state.kind === "loaded" && state.students.length === 0 && (
        <p className="text-sm">
          {filter === "all"
            ? "まだ生徒がいません。予約が入ると、ここに生徒が並びます。"
            : "条件に合う生徒がいません。絞り込みを「すべて」に戻してください。"}
        </p>
      )}
      {state.kind === "loaded" &&
        state.students.length > 0 &&
        visible.length === 0 && (
          <p className="text-sm">
            名前に合う生徒がいません。名前を直すか、欄を空にしてください。
          </p>
        )}
      {state.kind === "loaded" && visible.length > 0 && (
        <>
          <p className="text-sm text-text-muted">{visible.length} 人</p>
          <ul className="divide-y rounded-md border">
            {visible.map((student) => (
              <li key={student.student_id}>
                <button
                  type="button"
                  className="block w-full px-3 py-2 text-left text-sm hover:bg-surface"
                  onClick={() => onOpen(student.student_id)}
                >
                  <span className="block font-semibold">
                    {student.student_display_name ?? UNKNOWN_NAME}
                  </span>
                  <span className="block whitespace-pre-wrap">
                    {student.note ? excerptOf(student.note.excerpt) : "—"}
                  </span>
                  {student.note && (
                    <span className="block text-text-muted">
                      更新 {formatDateTime(student.note.updated_at)}
                    </span>
                  )}
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
    </div>
  );
}

/**
 * コーチのタブ「生徒のメモ」。生徒の一覧（画面 1。メモあり・なしの絞り込みと件数）から 1 人を開くと、その生徒のメモ（StudentNote。画面 2）に移る。
 * 「通話への参加」の「メモを見る」から来たとき（`initialStudentId`）は、すぐ画面 2 を開き、戻るは「通話への参加に戻る」（`onBackToLive`）。
 * 保存していない変更があるときの確認は親が出す（一覧に戻るときは `guard`、通話への参加に戻るときは親の画面の切り替え `onBackToLive` が確認を挟み、`onDirtyChange` で変更の有無を知らせる）。
 */
export function StudentNotes({
  api,
  initialStudentId,
  guard,
  onBackToLive,
  onDirtyChange,
}: {
  api: Pick<
    CoachApi,
    | "listMyStudentNotes"
    | "getMyStudentNote"
    | "saveMyStudentNote"
    | "deleteMyStudentNote"
  >;
  initialStudentId?: string;
  guard: (action: () => void) => void;
  onBackToLive: () => void;
  onDirtyChange: (dirty: boolean) => void;
}) {
  const [studentId, setStudentId] = useState<string | undefined>(
    initialStudentId,
  );
  // 通話への参加から開いたときだけ、戻る先は通話への参加（一覧から開き直したあとは一覧）
  // 名前で探す語。生徒を開いて一覧に戻っても残す
  const [nameQuery, setNameQuery] = useState("");
  const [fromLive, setFromLive] = useState(initialStudentId !== undefined);

  if (studentId === undefined) {
    return (
      <StudentList
        api={api}
        nameQuery={nameQuery}
        onNameQueryChange={setNameQuery}
        onOpen={(id) => {
          setFromLive(false);
          setStudentId(id);
        }}
      />
    );
  }
  return (
    <StudentNote
      api={api}
      studentId={studentId}
      backLabel={fromLive ? "通話への参加に戻る" : "一覧に戻る"}
      onBack={() =>
        fromLive ? onBackToLive() : guard(() => setStudentId(undefined))
      }
      onDirtyChange={onDirtyChange}
    />
  );
}
