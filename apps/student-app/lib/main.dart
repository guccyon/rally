import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'app.dart';
import 'session/draft_store.dart';
import 'session/session_store.dart';
import 'state/student_flow.dart';

Future<void> main() async {
  // 端末の保管の置き場所を読むのに、最初の画面より前にプラグインを使えるようにする
  WidgetsFlutterBinding.ensureInitialized();
  // 同梱した数字の書体 Barlow Condensed（SIL OFL 1.1）のライセンスを、ライセンスの画面に出す
  LicenseRegistry.addLicense(() async* {
    final text = await rootBundle.loadString('assets/fonts/OFL.txt');
    yield LicenseEntryWithLineBreaks(['Barlow Condensed'], text);
  });
  // 登録の結果を残す所（Web 版は localStorage、iOS / Android はアプリのファイル）を開いておく
  final sessionStore = await openSessionStore();
  // 送る前の相談を残す所も、登録の結果を読む前に開いておく
  final draftStore = await openDraftStore();
  final container = ProviderContainer(
    overrides: [
      sessionStoreProvider.overrideWithValue(sessionStore),
      draftStoreProvider.overrideWithValue(draftStore),
    ],
  );
  // 端末に残した登録の結果があれば、最初の画面を描く前に同じ生徒のホームにしておく（ホームの欄はこのあとサーバーから読む）
  container.read(studentFlowProvider.notifier).resumeSavedSession();
  runApp(
    UncontrolledProviderScope(container: container, child: const StudentApp()),
  );
}
