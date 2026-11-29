# 更新の仕組み

Yohaku Linuxでは、NixOS本体・Yohaku Linux・Niri Spatialを別々の更新対象として扱います。
自動更新は有効にせず、利用者が自分のタイミングで更新します。

## 更新対象の分離

| 更新対象 | 主な内容 | 更新方法 |
| --- | --- | --- |
| NixOS（Nixpkgs） | Linuxカーネル、ライブラリ、標準パッケージ | NixOS標準の方法で手動更新 |
| Yohaku Linux | 共通NixOSモジュール、標準設定、Yohakuの管理機能 | `yohaku-update` から手動更新 |
| Niri Spatial | 空間ワークスペース対応Niri本体 | 独立したFlake入力として個別に更新 |
| 利用者の設定 | ユーザー独自のパッケージ、サービス、設定ファイル | 利用者が管理 |

## 自動更新について

NixOS標準の `system.autoUpgrade.enable` はデフォルトで `false` です。
Yohaku Linuxではこの設定を変更しません。

Yohaku Linux自身の自動更新も行いません。更新の確認と適用は利用者が手動で行います。

## インストール後の構成

インストール時に作成される `/etc/nixos/flake.nix` は、次の入力を個別に参照します。

- `nixpkgs` — NixOSのパッケージとシステム構成
- `yohaku` — Yohaku Linuxの共通NixOSモジュール
- `niri-spatial` — 独立開発している空間ワークスペース対応Niri（`niri-spatial/depth-workspaces` の `main`）

`yohaku` は `nixpkgs` と `niri-spatial` をそれぞれ `follows` で共有します。
このため、入力名を指定して更新すれば、他の入力を意図せず一緒に更新せずに済みます。

Yohaku LinuxのNixOSモジュールは `yohaku.nixosModules.default` として公開しています。
Niri Spatialのパッケージはこのモジュールから標準値として指定しますが、利用者側のNixOS設定から別のNiriパッケージへ変更することもできます。

## Yohaku Linuxの更新

インストール済みの環境では、アプリケーションメニューの「Yohaku Linuxを更新」から起動するか、ターミナルで次を実行します。

```sh
sudo yohaku-update
```

更新確認では、現在のYohaku Linuxと参照先ブランチのリビジョンを比較します。
Yohaku Linuxに更新がある場合、Nixpkgsにも新しいリビジョンがあるか確認します。

Nixpkgsに更新がある場合は、先にNixOSを更新することをおすすめする案内を表示します。ただし、Yohaku Linuxの更新に必須とはしません。

- **NixOSを先に更新する** — `nixpkgs` 入力だけを更新してシステムに適用した後、Yohaku Linuxを更新します。
- **Yohaku Linuxだけ更新する** — NixOSの現在のリビジョンを維持したまま、`yohaku` 入力だけを更新します。
- **キャンセルする** — 何も変更しません。

更新処理は `flake.lock` の対象入力だけを更新し、`configuration.nix`、`hardware-configuration.nix`、利用者が作成した `local/` 以下のファイルは書き換えません。

更新後のシステム構築に失敗した場合は、更新前の `flake.lock` を復元し、新しい構成を適用しません。NixOSの世代管理も通常どおり利用できます。

## NixOS（Nixpkgs）の手動更新

Yohaku Linuxの更新とは独立して、NixOS側だけを更新できます。

```sh
cd /etc/nixos
sudo nix flake update nixpkgs
sudo nixos-rebuild switch --flake .#yohaku
```

これはNixpkgsのロックを更新してシステムを再構築します。Yohaku Linuxのリビジョンは変更しません。

## Niri Spatialの手動更新

Niri Spatialも独立した入力です。更新する場合は次を実行します。

```sh
cd /etc/nixos
sudo nix flake update niri-spatial
sudo nixos-rebuild switch --flake .#yohaku
```

Yohaku Linuxの更新やNixpkgsの更新では、Niri Spatialのソースリビジョンは自動的に進みません。
Niri Spatialの変更はデスクトップセッションに影響するため、更新前に変更内容と動作確認状況を確認してください。

## 更新チャンネル

最終的には次の2チャンネルを提供する方針です。

| チャンネル | Yohaku Linuxの参照先 | 用途 |
| --- | --- | --- |
| Stable | 公開済みのリリースタグ | 一般利用者向け |
| Testing | 開発ブランチ | 新機能・変更の検証向け |

現時点では安定版リリースをまだ作成していないため、開発用インストーラーはTestingに相当する `main` ブランチを参照します。Stableのリリースタグとチャンネル切り替え機能は、正式リリースを準備する段階で追加します。

チャンネルの変更はYohaku Linuxの参照先だけを切り替え、NixpkgsとNiri Spatialのロックは別々に維持します。

## 更新ポリシーの原則

- 自動更新は行わない。
- NixOS・Yohaku Linux・Niri Spatialを独立した入力として管理する。
- Yohaku Linuxの更新時には、NixOS側の更新を確認して先行更新を提案する。
- NixOSの更新は推奨するが、Yohaku Linuxの更新を妨げない。
- 利用者の設定やファイル構成をYohaku Linuxの更新で上書きしない。
- 更新が失敗した場合は新しい構成を適用せず、以前のロック状態を復元する。
