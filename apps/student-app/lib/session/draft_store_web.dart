import 'package:web/web.dart' as web;

import 'draft_store.dart';

/// Web 版の [DraftStore]。ブラウザーの localStorage に、このオリジンで 1 件だけ残す（再読み込みで戻っても読める）。
Future<DraftStore> openDraftStore() async => _LocalStorageDraftStore();

/// localStorage のキー
const _key = 'rally.student.drafts';

class _LocalStorageDraftStore implements DraftStore {
  @override
  Map<String, String> read(String studentId) {
    try {
      final raw = web.window.localStorage.getItem(_key);
      return raw == null ? {} : decodeDrafts(raw, studentId);
    } on Object {
      // localStorage を使えないブラウザーは、残していないものとして扱う
      return {};
    }
  }

  @override
  void save(String studentId, Map<String, String> drafts) {
    try {
      final raw = encodeDrafts(studentId, drafts);
      if (decodeDrafts(raw, studentId).isEmpty) {
        web.window.localStorage.removeItem(_key);
      } else {
        web.window.localStorage.setItem(_key, raw);
      }
    } on Object {
      // 残せなくても開いている間はそのまま使える
    }
  }

  @override
  void clear() {
    try {
      web.window.localStorage.removeItem(_key);
    } on Object {
      // 消せなくても持ち主の生徒 ID が違えば読まれない
    }
  }
}
