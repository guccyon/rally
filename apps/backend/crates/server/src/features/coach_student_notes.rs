//! コーチの生徒のメモ（`GET /coaches/me/student-notes`・`GET`・`PUT`・`DELETE /coaches/me/students/{student_id}/note`）。
//! メモの保存先と「自分の生徒」の照会（予約・動画の保存先から読む）を渡し、生徒の表示名はアカウントの保存先から読む。

use application::matching::{
    DeleteMyStudentNote, GetMyStudentNote, ListMyStudentNotes, SaveMyStudentNote,
};
use axum::Router;

use crate::ports::Ports;

pub(super) fn router<P: Ports>(ports: &P) -> Router {
    interface::coach_student_notes_router(
        ListMyStudentNotes::new(
            ports.coach_student_notes(),
            ports.coach_students(),
            ports.accounts(),
        ),
        GetMyStudentNote::new(
            ports.coach_student_notes(),
            ports.coach_students(),
            ports.accounts(),
            ports.clock(),
        ),
        SaveMyStudentNote::new(
            ports.coach_student_notes(),
            ports.coach_students(),
            ports.accounts(),
            ports.clock(),
        ),
        DeleteMyStudentNote::new(
            ports.coach_student_notes(),
            ports.coach_students(),
            ports.accounts(),
            ports.clock(),
        ),
        ports.tokens(),
    )
}
