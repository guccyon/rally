import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/session/file_draft_store.dart';

/// iOS / Android の [FileDraftStore]（tk-126）。起動し直しは、同じファイルを指す新しい [FileDraftStore] で再現する
void main() {
  const alice = 'student-alice';
  const bob = 'student-bob';
  const drafts = {'thread-1': '来週の予約を変えたいです', 'thread-2': 'フォームを見てください'};

  late Directory directory;
  late File file;

  setUp(() {
    directory = Directory.systemTemp.createTempSync('rally_draft_test');
    file = File('${directory.path}/support/rally_student_drafts.json');
  });
  tearDown(() => directory.deleteSync(recursive: true));

  test('保存が無いとき read は {} を返す', () {
    expect(FileDraftStore(file).read(alice), isEmpty);
  });

  test('親のディレクトリが無くても save でき、起動し直して作り直したものから同じ drafts が読める', () {
    expect(file.parent.existsSync(), isFalse);
    FileDraftStore(file).save(alice, drafts);

    expect(FileDraftStore(file).read(alice), drafts);
  });

  test('別の生徒 ID の read は {} で、持ち主の分は残る', () {
    FileDraftStore(file).save(alice, drafts);
    expect(FileDraftStore(file).read(bob), isEmpty);
    expect(FileDraftStore(file).read(alice), drafts);
  });

  test('save し直すと置き換わり、一時ファイルが残らない', () {
    final store = FileDraftStore(file)..save(alice, drafts);
    store.save(alice, {'thread-3': '新しい本文'});
    expect(FileDraftStore(file).read(alice), {'thread-3': '新しい本文'});
    expect(File('${file.path}.tmp').existsSync(), isFalse);
  });

  test('clear のあとは起動し直しても {} で、保存が無いときの clear も例外にならない', () {
    final store = FileDraftStore(file);
    expect(store.clear, returnsNormally);

    store.save(alice, drafts);
    store.clear();
    expect(FileDraftStore(file).read(alice), isEmpty);
    expect(store.clear, returnsNormally);
  });

  test('本文が空か空白だけの項目は保存されず、全部が空なら read は {}', () {
    final store = FileDraftStore(file)
      ..save(alice, {'empty': '', 'spaces': ' \n\t', 'kept': '本文'});
    expect(FileDraftStore(file).read(alice), {'kept': '本文'});

    store.save(alice, {'a': '', 'b': '  '});
    expect(FileDraftStore(file).read(alice), isEmpty);
  });

  test('壊れた JSON・形が合わない値・読めないバイト列は {}', () {
    file.parent.createSync(recursive: true);
    final bad = <String>[
      '{"student_id": "$alice", "drafts": ',
      '[]',
      '{"drafts": {"t": "本文"}}',
      '{"student_id": "$alice", "drafts": "text"}',
      '{"student_id": "$alice", "drafts": {"t": 1}}',
    ];
    for (final raw in bad) {
      file.writeAsStringSync(raw);
      expect(FileDraftStore(file).read(alice), isEmpty, reason: raw);
    }

    file.writeAsBytesSync([0xff, 0xfe, 0x00]);
    expect(FileDraftStore(file).read(alice), isEmpty);
  });

  test('読めない・書けない置き場所でも save・read・clear が例外を投げない', () {
    // 残す先がディレクトリになっている
    Directory(file.path).createSync(recursive: true);
    final store = FileDraftStore(file);
    expect(() => store.save(alice, drafts), returnsNormally);
    expect(store.read(alice), isEmpty);
    expect(store.clear, returnsNormally);

    // 親がファイルになっていて、ディレクトリを作れない
    final blocked = File('${directory.path}/blocker')..writeAsStringSync('x');
    final under = FileDraftStore(File('${blocked.path}/rally_student_drafts.json'));
    expect(() => under.save(alice, drafts), returnsNormally);
    expect(under.read(alice), isEmpty);
    expect(under.clear, returnsNormally);
  });

  test('返した Map を呼び手が変えても保存に響かない', () {
    FileDraftStore(file).save(alice, drafts);
    final store = FileDraftStore(file);
    final first = store.read(alice);
    try {
      first['thread-1'] = '書き換え';
      first['extra'] = '足した';
      first.remove('thread-2');
    } on UnsupportedError {
      // 変更不可の Map を返す作りでもよい
    }
    expect(store.read(alice), drafts);
    expect(FileDraftStore(file).read(alice), drafts);
  });
}
