# Yohaku Linuxのアーキテクチャ

## 開発方針

Yohaku LinuxはNixOSをベースとしたLinuxディストリビューションの開発プロジェクトです。初期段階では、開発者が使用しているNixOSの設定を整理し、再利用できるデスクトップ環境として構成・検証します。

現在の共通設定は次のとおりです。

- Niri、Ly、Xwayland、XDGポータル
- 日本語ロケール、Fcitx5・Mozc、日本語フォント
- Foot、Fuzzel、Waybar、Mako、Wayland関連ツール
- NetworkManager、Asia/Tokyo、Nix Flakes、nix-ld
- Niri Spatial（`niri-spatial/depth-workspaces`）を使った空間ワークスペース対応

## リポジトリの役割

- `yohaku-linux/os`：共通NixOSモジュール、開発用Live ISO、インストーラー、Yohakuの管理機能。
- `nxc-project/nixos-json-controller`：独立して開発するNXCプロジェクト。初期構成には統合しません。
- `niri-spatial/depth-workspaces`：Niriをベースに空間ワークスペース機能を開発する独立プロジェクト。Yohaku Linuxとは別のリポジトリとして管理します。

## 個人設定との境界

ディストリビューション共通の設定には、次のものを含めません。

- 特定PCのハードウェア設定やファイルシステムUUID
- 開発者個人のユーザーアカウントやホスト名
- Chrome、VS Code、Obsidian、Vesktopなど個人用アプリケーション
- Dockerや開発ツールなど、標準デスクトップに必須ではないもの

開発ツールは任意の `nixos/profiles/developer.nix` に分離しています。

インストール後のユーザー設定は `/etc/nixos/configuration.nix` と `/etc/nixos/local/` 以下で管理します。Yohaku Linuxの更新機能は、これらのファイルを上書きしません。

`system.stateVersion` はマシンごとのNixOS設定に属するため、共通モジュールでは指定しません。インストーラーでは `/etc/nixos/local/system.nix` に設定し、Live ISOではNixOSのインストーラーモジュールが定義する値を使用します。

## Flakeモジュールの提供

Yohaku Linuxは、共通設定を `nixosModules.default` として公開します。

利用者の環境では、次の依存関係を別々のFlake入力として管理します。

- `nixpkgs`：NixOS本体とパッケージ
- `yohaku`：Yohaku Linuxの共通設定と管理機能
- `niri-spatial`：空間ワークスペース対応Niri

Yohaku LinuxのNixOSモジュールは、Niri Spatialのパッケージを標準値として指定します。利用者は自分の設定から別のNiriパッケージに差し替えることもできます。

## 更新ポリシー

NixOS・Yohaku Linux・Niri Spatialを独立して更新します。

- NixOSの自動更新はNixOS標準のデフォルト（無効）のままにします。
- Yohaku Linuxの自動更新は行いません。
- Niri Spatialの自動更新も行いません。
- 更新は利用者が手動で実行します。
- Yohaku Linuxの更新時にはNixpkgsの更新有無を確認し、先にNixOSを更新することをおすすめします。ただし、Yohaku Linuxの更新に必須にはしません。
- 更新処理は対象のFlake入力だけを進め、ユーザー設定ファイルやディレクトリ構成を変更しません。

詳細は[更新の仕組み](updates.md)を参照してください。

## インストーラーの初期仕様

初版のインストーラーは、開発者が使用するNixOSのディスク構成に合わせています。

- UEFI
- GPT
- 1 GiBのFAT32 EFIシステムパーティション
- 残りの容量を使用するext4ルートパーティション
- systemd-boot
- Swapなし

内蔵の固定ディスクを自動検出し、候補が1台なら自動選択、複数台なら一覧から選択します。USB接続およびリムーバブルディスクは候補から除外します。選択したディスクは明示的な確認後に全消去します。

インストール時にはユーザー名とホスト名を設定し、パスワードはシステム構築後に対話的に設定します。ディスク暗号化、既存パーティションの保持、デュアルブートはまだ未対応です。

## 今後のマイルストーン

1. Flakeモジュールとインストーラーを含むLive ISOをビルドする。
2. 専用の仮想ディスクを使い、QEMUでインストールから初回起動まで検証する。
3. Lyへのログイン、Niri、日本語入力、ネットワーク、sudoを確認する。
4. 実機でWi-Fi、音声、Bluetooth、GPUなどの互換性を検証する。
5. StableリリースとTestingチャンネルを整備する。
6. ディスク暗号化、Secure Boot、インストーラーの改善を検討する。
