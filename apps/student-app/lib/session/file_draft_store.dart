import 'dart:io';

import 'draft_store.dart';

/// 端末のファイル 1 つに残す [DraftStore]（iOS / Android）。アプリを止めて起動し直しても読める。
/// 読めない・残せない・消せないときも例外は投げない
class FileDraftStore implements DraftStore {
  FileDraftStore(this.file);

  /// 残す先。親のディレクトリがなければ残すときに作る
  final File file;

  @override
  Map<String, String> read(String studentId) {
    try {
      if (!file.existsSync()) return {};
      return decodeDrafts(file.readAsStringSync(), studentId);
    } on Object {
      return {};
    }
  }

  @override
  void save(String studentId, Map<String, String> drafts) {
    final raw = encodeDrafts(studentId, drafts);
    if (decodeDrafts(raw, studentId).isEmpty) {
      clear();
      return;
    }
    // 書きかけで止まっても前の保存が壊れないよう、別のファイルに書いてから置き換える
    final temp = File('${file.path}.tmp');
    try {
      file.parent.createSync(recursive: true);
      temp.writeAsStringSync(raw, flush: true);
      temp.renameSync(file.path);
    } on Object {
      // 残せなくても開いている間はそのまま使える
    }
  }

  @override
  void clear() {
    try {
      if (file.existsSync()) file.deleteSync();
    } on Object {
      // 消せなくても持ち主の生徒 ID が違えば読まれない
    }
  }
}
