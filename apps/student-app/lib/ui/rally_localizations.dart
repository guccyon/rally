import 'package:flutter/cupertino.dart';
import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';

/// アプリのローカライズの設定（#1699）。MaterialApp に渡す値をここ 1 か所に置き、app.dart と試験の枠（test/support/pump.dart）が同じものを使う。
/// ダイアログの読み上げの名前など、フレームワークの既定の文言を日本語にする。
const rallyLocale = Locale('ja');

const rallySupportedLocales = [Locale('ja')];

const rallyLocalizationsDelegates = <LocalizationsDelegate<dynamic>>[
  GlobalMaterialLocalizations.delegate,
  GlobalWidgetsLocalizations.delegate,
  GlobalCupertinoLocalizations.delegate,
];
