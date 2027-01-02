import 'dart:convert';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/session/draft_store.dart';

/// 送る前の相談を端末に置く [DraftStore]（tk-126）。Memory 版と、Web 版・ファイル版が共有する形の変換
/// （[encodeDrafts] / [decodeDrafts]）を確かめる。Web 版の localStorage での実際の読み書きは VM では動かせず、ここでは確かめない
void main() {
  const alice = 'student-alice';
  const bob = 'student-bob';
  const drafts = {'thread-1': '来週の予約を変えたいです', 'thread-2': 'フォームを見てください'};

  group('MemoryDraftStore', () {
    test('保存が無いとき read は {} を返す', () {
      expect(MemoryDraftStore().read(alice), isEmpty);
    });

    test('save のあと同じ生徒で read すると同じ drafts が返る', () {
      final store = MemoryDraftStore()..save(alice, drafts);
      expect(store.read(alice), drafts);
    });

    test('save し直すと置き換わる', () {
      final store = MemoryDraftStore()..save(alice, drafts);
      store.save(alice, {'thread-3': '新しい本文'});
      expect(store.read(alice), {'thread-3': '新しい本文'});
    });

    test('別の生徒 ID で read すると {} が返り、持ち主の分は残っている', () {
      final store = MemoryDraftStore()..save(alice, drafts);
      expect(store.read(bob), isEmpty);
      expect(store.read(alice), drafts);
    });

    test('clear のあとは {} になり、保存が無いときの clear も例外にならない', () {
      final store = MemoryDraftStore();
      expect(store.clear, returnsNormally);

      store.save(alice, drafts);
      store.clear();
      expect(store.read(alice), isEmpty);
    });

    test('本文が空か空白だけの項目は保存されない', () {
      final store = MemoryDraftStore()
        ..save(alice, {
          'empty': '',
          'spaces': '   ',
          'newline': '\n\t ',
          'ideographic': '　',
          'kept': 'こんにちは',
        });
      expect(store.read(alice), {'kept': 'こんにちは'});
    });

    test('本文は trim せずそのまま保存する', () {
      final store = MemoryDraftStore()..save(alice, {'t': '  前後に空白 \n'});
      expect(store.read(alice), {'t': '  前後に空白 \n'});
    });

    test('全部が空なら read は {} で、前の保存も残らない', () {
      final store = MemoryDraftStore()..save(alice, drafts);
      store.save(alice, {'thread-1': '', 'thread-2': ' '});
      expect(store.read(alice), isEmpty);
    });

    test('別の生徒の save は前の生徒の分を置き換える', () {
      final store = MemoryDraftStore()..save(alice, drafts);
      store.save(bob, {'thread-9': 'bob の相談'});
      expect(store.read(alice), isEmpty);
      expect(store.read(bob), {'thread-9': 'bob の相談'});
    });

    test('返した Map を呼び手が変えても保存に響かない', () {
      final store = MemoryDraftStore()..save(alice, drafts);
      final first = store.read(alice);
      try {
        first['thread-1'] = '書き換え';
        first['extra'] = '足した';
        first.remove('thread-2');
      } on UnsupportedError {
        // 変更不可の Map を返す作りでもよい
      }
      expect(store.read(alice), drafts);
    });

    test('save に渡した Map を呼び手があとで変えても保存に響かない', () {
      final mine = Map<String, String>.of(drafts);
      final store = MemoryDraftStore()..save(alice, mine);
      mine['thread-1'] = '書き換え';
      mine['extra'] = '足した';
      expect(store.read(alice), drafts);
    });
  });

  group('保存の形の変換（Web 版・ファイル版が共有）', () {
    test('保存の形は student_id と drafts だけで、読み直すと同じ drafts になる', () {
      final json = jsonDecode(encodeDrafts(alice, drafts)) as Map<String, dynamic>;
      expect(json.keys, unorderedEquals(['student_id', 'drafts']));
      expect(json['student_id'], alice);
      expect(json['drafts'], drafts);

      expect(decodeDrafts(encodeDrafts(alice, drafts), alice), drafts);
    });

    test('空の本文は保存の形に持たない', () {
      final json =
          jsonDecode(encodeDrafts(alice, {'a': '', 'b': '  ', 'c': '本文'}))
              as Map<String, dynamic>;
      expect(json['drafts'], {'c': '本文'});
    });

    test('持ち主の生徒 ID が違うと {} になる', () {
      expect(decodeDrafts(encodeDrafts(alice, drafts), bob), isEmpty);
    });

    test('壊れた JSON は {} になる', () {
      expect(decodeDrafts('not json', alice), isEmpty);
      expect(decodeDrafts('{"student_id": "$alice", "drafts": ', alice), isEmpty);
      expect(decodeDrafts('', alice), isEmpty);
    });

    test('形が合わない値は {} になる', () {
      final bad = <String>[
        '[]',
        'null',
        '"text"',
        '42',
        // student_id が無い
        jsonEncode({'drafts': drafts}),
        // student_id が String でない
        jsonEncode({'student_id': 1, 'drafts': drafts}),
        // drafts が無い
        jsonEncode({'student_id': alice}),
        // drafts が Map でない
        jsonEncode({'student_id': alice, 'drafts': 'text'}),
        jsonEncode({'student_id': alice, 'drafts': ['a', 'b']}),
        jsonEncode({'student_id': alice, 'drafts': null}),
        // 値が String でない
        jsonEncode({'student_id': alice, 'drafts': {'t': 1}}),
        jsonEncode({'student_id': alice, 'drafts': {'t': null}}),
        jsonEncode({'student_id': alice, 'drafts': {'t': ['x']}}),
        // 1 つでも String でない値があれば、ほかの項目も返さない
        jsonEncode({'student_id': alice, 'drafts': {'ok': '本文', 'ng': 1}}),
      ];
      for (final raw in bad) {
        expect(decodeDrafts(raw, alice), isEmpty, reason: raw);
      }
    });

    test('読み直した Map を呼び手が変えても、もう一度読み直した結果に響かない', () {
      final raw = encodeDrafts(alice, drafts);
      final first = decodeDrafts(raw, alice);
      try {
        first['thread-1'] = '書き換え';
      } on UnsupportedError {
        // 変更不可でもよい
      }
      expect(decodeDrafts(raw, alice), drafts);
    });
  });

  test('draftStoreProvider は差し替えないとき、開いている間だけのメモリ', () {
    final container = ProviderContainer();
    addTearDown(container.dispose);
    final store = container.read(draftStoreProvider);
    expect(store, isA<MemoryDraftStore>());
    store.save(alice, drafts);
    expect(container.read(draftStoreProvider).read(alice), drafts);

    final other = ProviderContainer();
    addTearDown(other.dispose);
    expect(other.read(draftStoreProvider).read(alice), isEmpty);
  });
}
