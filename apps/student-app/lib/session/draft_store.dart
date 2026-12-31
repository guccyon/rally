import 'dart:convert';

import 'package:flutter_riverpod/flutter_riverpod.dart';

export 'draft_store_stub.dart'
    if (dart.library.js_interop) 'draft_store_web.dart'
    show openDraftStore;

/// 送る前の相談の本文（スレッド ID → 本文）を、持ち主の生徒 ID つきで保存の形（JSON の文字列）にする。
/// 空・空白だけの本文は持たない（本文そのものは trim しない）。残る項目が 0 なら空の `{}` の drafts になる
String encodeDrafts(String studentId, Map<String, String> drafts) => jsonEncode({
  'student_id': studentId,
  'drafts': {
    for (final entry in drafts.entries)
      if (entry.value.trim().isNotEmpty) entry.key: entry.value,
  },
});

/// [encodeDrafts] の逆。持ち主が [studentId] でない・形が合わない・壊れた値は `{}`。例外は投げない
Map<String, String> decodeDrafts(String raw, String studentId) {
  try {
    final json = jsonDecode(raw) as Map<String, dynamic>;
    if (json['student_id'] != studentId) return {};
    final drafts = json['drafts'] as Map<String, dynamic>;
    return {
      for (final entry in drafts.entries)
        if ((entry.value as String).trim().isNotEmpty)
          entry.key: entry.value as String,
    };
  } on Object {
    return {};
  }
}

/// 送る前の相談を端末に残す所（ポート）。1 端末に 1 人分だけ持つ。本物は [openDraftStore]（Web 版はブラウザーの
/// localStorage、iOS / Android はアプリのファイル）、テストは [MemoryDraftStore]（[draftStoreProvider]）
abstract class DraftStore {
  /// [studentId] の送る前の相談。持ち主が違う・保存が無い・読めないときは `{}`。呼び手が変えても保存に響かない。例外は投げない
  Map<String, String> read(String studentId);

  /// [studentId] の [drafts] で置き換えて残す。空の本文は残さず、残る項目が 0 なら [clear] と同じ。例外は投げない
  void save(String studentId, Map<String, String> drafts);

  /// 残した相談を消す。例外は投げない
  void clear();
}

/// 開いている間だけ持つ [DraftStore]（テストと、端末の保管の置き場所が分からないとき）
class MemoryDraftStore implements DraftStore {
  String? _raw;

  @override
  Map<String, String> read(String studentId) {
    final raw = _raw;
    return raw == null ? {} : decodeDrafts(raw, studentId);
  }

  @override
  void save(String studentId, Map<String, String> drafts) {
    final raw = encodeDrafts(studentId, drafts);
    _raw = decodeDrafts(raw, studentId).isEmpty ? null : raw;
  }

  @override
  void clear() => _raw = null;
}

/// 送る前の相談を残す所。`main` が [openDraftStore] で開いたもので差し替える。
/// 差し替えないとき（テスト・画面のキャプチャ）は開いている間だけのメモリ
final draftStoreProvider = Provider<DraftStore>((ref) => MemoryDraftStore());
