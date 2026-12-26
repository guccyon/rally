"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useCallback, useMemo, useState } from "react";

import { createApiClient } from "@/api/client";
import { headquartersApi } from "@/api/headquarters";
import { Notice } from "@/components/ui/Notice";
import { Section } from "@/components/ui/Section";

import {
  ACCEPTANCE_STATUSES,
  type CoachAcceptanceFilter,
  CoachAcceptanceList,
  type CoachListReloadRequest,
  SPORTS,
} from "./CoachAcceptanceList";
import { CoachRegistration } from "./CoachRegistration";

/** 「コーチの受付」の画面の URL。 */
export const COACH_ACCEPTANCE_PATH = "/headquarters/coaches";

/** URL に絞り込みを残すクエリの名前（契約の `listCoaches` のクエリと同じ）。 */
const STATUS_QUERY = "acceptance_status";
const SPORT_QUERY = "sport";
const NAME_QUERY = "q";
const INACTIVE_QUERY = "inactive";
const UNHANDLED_LOW_RATED_QUERY = "has_unhandled_low_rated";
const UNANSWERED_QUERY = "has_unanswered";
const OVERDUE_VIDEO_QUERY = "has_overdue_video";

/** 絞り込みを残した「コーチの受付」の URL。「すべて」の条件はクエリに出さない。 */
export function coachAcceptancePath(filter: CoachAcceptanceFilter): string {
  const query = new URLSearchParams();
  if (filter.acceptanceStatus !== "") query.set(STATUS_QUERY, filter.acceptanceStatus);
  if (filter.sport !== "") query.set(SPORT_QUERY, filter.sport);
  if (filter.q !== "") query.set(NAME_QUERY, filter.q);
  if (filter.inactive) query.set(INACTIVE_QUERY, "true");
  if (filter.hasUnhandledLowRated) query.set(UNHANDLED_LOW_RATED_QUERY, "true");
  if (filter.hasUnanswered) query.set(UNANSWERED_QUERY, "true");
  if (filter.hasOverdueVideo) query.set(OVERDUE_VIDEO_QUERY, "true");
  const search = query.toString();
  return search === "" ? COACH_ACCEPTANCE_PATH : `${COACH_ACCEPTANCE_PATH}?${search}`;
}

/**
 * URL のクエリから絞り込みを読む。契約の値でなければ「すべて」として扱う（`inactive`・`has_unhandled_low_rated`・`has_unanswered`・`has_overdue_video` は `true` のときだけ絞る）。
 * 検索語は前後の空白を除いてそのまま使う（長すぎる語はサーバーの 422 の理由を一覧に出す）。
 */
export function coachAcceptanceFilterFrom(params: Pick<URLSearchParams, "get">): CoachAcceptanceFilter {
  const status = params.get(STATUS_QUERY);
  const sport = params.get(SPORT_QUERY);
  return {
    acceptanceStatus: ACCEPTANCE_STATUSES.find((value) => value === status) ?? "",
    sport: SPORTS.find((value) => value === sport) ?? "",
    q: params.get(NAME_QUERY)?.trim() ?? "",
    inactive: params.get(INACTIVE_QUERY) === "true",
    hasUnhandledLowRated: params.get(UNHANDLED_LOW_RATED_QUERY) === "true",
    hasUnanswered: params.get(UNANSWERED_QUERY) === "true",
    hasOverdueVideo: params.get(OVERDUE_VIDEO_QUERY) === "true",
  };
}

/**
 * 本部の画面: コーチの一覧で受付の状態を見て、受付を止める・再開する。
 * 絞り込みは URL のクエリ（`?acceptance_status=&sport=&q=&inactive=true&has_unhandled_low_rated=true&has_unanswered=true&has_overdue_video=true`）に残し、再読み込み・共有で同じ一覧を開く。
 */
export function CoachAcceptanceHome({
  token,
  initialFilter,
}: {
  token: string;
  initialFilter?: CoachAcceptanceFilter;
}) {
  const api = useMemo(() => headquartersApi(createApiClient(token)), [token]);
  const router = useRouter();
  // 絞り込みを変えるたびに履歴を積まず URL だけを置き換える（戻るで条件を 1 つずつ戻さない）。
  const keepInUrl = useCallback(
    (filter: CoachAcceptanceFilter) => router.replace(coachAcceptancePath(filter), { scroll: false }),
    [router],
  );
  // 登録のあとに今の絞り込みのまま一覧を読み直す頼みと、成功の知らせ（絞り込みで出ないときは一言足す）。
  const [reloadRequest, setReloadRequest] = useState<CoachListReloadRequest | undefined>();
  const [registered, setRegistered] = useState<string | null>(null);
  const afterRegistered = useCallback(({ coachId, displayName }: { coachId: string; displayName: string }) => {
    const message = `コーチ「${displayName}」を登録しました。一覧を読み直しました。`;
    setRegistered(message);
    setReloadRequest((current) => ({
      id: (current?.id ?? 0) + 1,
      onLoaded: (coaches) => {
        if (coaches !== null && !coaches.some((coach) => coach.coach_id === coachId)) {
          setRegistered(`${message}今の絞り込みには出ていません。絞り込みを外すと見えます。`);
        }
      },
    }));
  }, []);
  return (
    <>
      <p className="mb-4 text-sm">
        <Link href="/headquarters" className="text-primary underline">
          本部の画面へ戻る
        </Link>
      </p>
      <CoachRegistration api={api} onRegistered={afterRegistered} />
      <Section title="コーチの受付">
        {registered && (
          <div className="mb-4">
            <Notice status="success" message={registered} />
          </div>
        )}
        <CoachAcceptanceList
          api={api}
          initialFilter={initialFilter}
          onFilterChange={keepInUrl}
          reloadRequest={reloadRequest}
        />
      </Section>
    </>
  );
}
