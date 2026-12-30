# Yohaku Home デスクトッププレビュー

Niri Spatial の空のワークスペースに入力欄を置きます。ウィンドウがあるときは隠れます。入力欄をクリックするか Ctrl+Shift+F12 を押すと回答と入力欄が重なって表示されます。Esc で閉じます。会話と Items の管理は [Yohaku Home](https://github.com/yohaku-linux/yohaku-home) 側に任せます。

## 隔離環境での試用

このディレクトリは任意の検証用構成です。通常ログインやインストーラーには組み込んでいません。ランチャー自体にサンドボックスを作る機能はありません。

1. 使い捨ての Linux 環境で、空の HOME と所有者専用の XDG_RUNTIME_DIR（0700）を用意します。ネットワークは lo のみとし、ホストの資格情報、セッションバス、表示ソケットを渡さないでください。合成 Wayland 親をこの環境で起動し、WAYLAND_DISPLAY に同ディレクトリのソケット名を指定します。
2. ぼかし対応の Niri Spatial、Python 3.11 以降、PyGObject、GTK 3、GtkLayerShell 0.1、対応する Home を用意します。Home の起動用実行ファイルは引数なしで動作し、環境を継承して終了まで常駐するものを指定します。検証用 Bot 1件とローカル応答器を設定します。日本語入力の試験には隔離内の Fcitx5 と Mozc が必要です。
3. このディレクトリで次を実行します。最後のパスは用意したものに置き換えてください。

```sh
python3 -B -m unittest -v
niri validate --config "$PWD/preview.kdl"
python3 -B preview.py /path/to/home-launcher
```

4. Niri 起動時にパネルが Home を一度起動します。空面とアプリ前面で表示を確認し、専用キーから検証文を送り、Home と同じ会話に届くことを確認します。終了時は Home を終了し、パネル消失後に Ctrl+Shift+F10 で検証用 Niri を終了します。

起動ごとに新しい専用ディレクトリを割り当てます。Home の YOHAKU_DESKTOP_SOCKET は home.sock（0600）、パネルの表示要求は show.sock です。v1 の state と send のみを使い、失敗時は自動再送しません。以前のソケットは再利用しません。単一出力での試用を想定しています。
