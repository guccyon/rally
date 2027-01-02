import 'dart:io';

import 'package:path_provider/path_provider.dart';

import 'draft_store.dart';
import 'file_draft_store.dart';

/// 残す先のファイル名（アプリの Application Support の下）
const _fileName = 'rally_student_drafts.json';

/// Web 版のほか（iOS / Android）の [DraftStore]。アプリの Application Support のファイルに 1 件だけ残す。
/// 置き場所が分からないときは開いている間だけメモリに持つ（アプリは落とさない）
Future<DraftStore> openDraftStore() async {
  try {
    final directory = await getApplicationSupportDirectory();
    return FileDraftStore(File('${directory.path}/$_fileName'));
  } on Object {
    return MemoryDraftStore();
  }
}
