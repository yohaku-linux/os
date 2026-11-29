# Yohaku Linuxのインストール

開発用Live ISOには、実験段階の対話式インストーラーが含まれています。
現在のインストーラーはUEFIで起動したx86_64 PCを対象にしています。

## インストーラーの起動

1. Yohaku LinuxのLive ISOをUEFIモードで起動します。
2. 必要に応じてネットワークに接続します。
3. Fuzzelから「Install Yohaku Linux」を起動するか、Footで次のコマンドを実行します。

   ```sh
   yohaku-install
   ```

4. インストーラーが内蔵の固定ディスクを検出します。
   - 対象が1台なら自動選択します。
   - 複数台なら一覧から選択します。
   - リムーバブルディスクとUSB接続ディスクは候補から除外します。
5. 表示されたディスク名・モデル・容量を確認します。指定された確認文字列を入力すると、ディスク全体が消去されます。
6. ユーザー名とホスト名を入力します。
7. インストール完了後、新しいユーザーのログインパスワードを設定します。
8. 再起動前にインストールUSBを取り外します。

## 標準ディスク構成

初版では、開発者が使用しているNixOS環境に合わせた構成を採用します。

- アーキテクチャ：`x86_64-linux`
- 起動方式：UEFI
- パーティションテーブル：GPT
- EFIシステムパーティション：1 GiB / FAT32
- ルートパーティション：残りの領域 / ext4
- ブートローダー：systemd-boot
- Swap：なし
- インストール先ディスクの最小容量：20 GiB

利用者がパーティションを手動で作成・調整する必要はありません。選択したディスク全体を初期化して、この構成を自動作成します。

リムーバブルディスクとUSB接続ディスクは、Live ISO自身を誤って選択しないよう候補から除外します。ただし、接続方式を完全に判別できない外付けストレージもあるため、消去前に表示されるデバイス名・モデル・容量を必ず確認してください。

既存パーティションの保持、デュアルブート、ディスク暗号化、Btrfs、独自パーティション構成、Swap、Secure Bootにはまだ対応していません。Secure BootはUEFI設定で無効にしてください。必要なデータが入っているディスクには使用しないでください。

## ユーザーアカウント

インストーラーでは、ユーザー名とホスト名を設定します。作成したユーザーは通常ユーザーとして登録され、`wheel` と `networkmanager` グループに所属します。

パスワードはNixOSのインストール完了後に `nixos-enter` と `passwd` で設定します。パスワードをNix設定ファイルやGitHubリポジトリに書き込むことはありません。rootのパスワード設定は省略し、作成したユーザーでログインして、必要なときに自分のパスワードでsudoを利用します。

## インストール後の設定ファイル

インストール先の `/etc/nixos/` には、次のファイルを作成します。

- `flake.nix` — Nixpkgs、Yohaku Linux、Niri Spatialを独立したFlake入力として定義します。
- `flake.lock` — インストール時に解決した各入力のリビジョンを固定します。
- `configuration.nix` — ハードウェア設定と利用者側の設定を読み込みます。
- `hardware-configuration.nix` — インストール先のPCに合わせて自動生成します。
- `local/system.nix` — ユーザー名、ホスト名、stateVersionなど、インストール時の個別設定を保持します。

Yohaku Linuxの共通設定は、GitHubから `yohaku.nixosModules.default` として読み込みます。共通設定をローカルへコピーしないため、Yohaku Linuxの更新でユーザーの設定ファイルを上書きしません。ユーザーは `configuration.nix` や `local/` 以下に、自由にNixOSの設定を追加できます。

インストール時点の開発用設定は、Yohaku Linuxの `main` ブランチと、独立リポジトリ `niri-spatial/depth-workspaces` の `main` ブランチを参照します。正式なStableリリースはまだありません。

## 更新について

NixOS本体、Yohaku Linux、Niri Spatialは、それぞれ独立して管理します。自動更新は有効にせず、手動更新を基本とします。

インストール済みシステムでは、Fuzzelの「Yohaku Linuxを更新」または次のコマンドからYohaku Linuxを更新できます。

```sh
sudo yohaku-update
```

Yohaku Linuxの更新時にNixpkgs側にも新しいリビジョンがあれば、先にNixOSを更新することをおすすめする案内を表示します。ただし、NixOSの更新は必須ではなく、Yohaku Linuxだけを更新することもできます。

詳しくは[更新の仕組み](updates.md)を参照してください。

## QEMUでインストールをテストする

最初のインストールテストは、必ず専用の仮想ディスクで行ってください。物理ディスクを使ってテストしないでください。

40 GiBの仮想ディスクを作成し、OVMFのUEFIファームウェアを取得します。

```sh
nix shell nixpkgs#qemu --command qemu-img create -f qcow2 yohaku-test-disk.qcow2 40G
OVMF_FD="$(nix build nixpkgs#OVMF.fd --no-link --print-out-paths)/FV/OVMF.fd"
```

Live ISOと仮想ディスクを接続して起動します。

```sh
ISO="$(find -L result/iso -maxdepth 1 -name '*.iso' -print -quit)"

nix shell nixpkgs#qemu --command \
  qemu-system-x86_64 \
  -bios "$OVMF_FD" \
  -m 4096 \
  -smp 4 \
  -device qemu-xhci,id=xhci \
  -device usb-tablet,bus=xhci.0 \
  -device virtio-vga-gl \
  -display gtk,gl=on \
  -nic user,model=virtio-net-pci \
  -drive file=yohaku-test-disk.qcow2,if=virtio,format=qcow2 \
  -cdrom "$ISO" \
  -boot d
```

Liveセッションで「Install Yohaku Linux」を起動します。対象ディスクが1台だけなら、40 GiBの仮想ディスクが自動選択されるはずです。選択されたディスクが仮想ディスクであることを確認してから、消去を確定してください。インストールを完了し、VM内では再起動せずに終了します。

QEMUを閉じ、ISOを外して同じ仮想ディスクから起動します。OVMFは引き続き指定します。

```sh
nix shell nixpkgs#qemu --command \
  qemu-system-x86_64 \
  -bios "$OVMF_FD" \
  -m 4096 \
  -smp 4 \
  -device qemu-xhci,id=xhci \
  -device usb-tablet,bus=xhci.0 \
  -device virtio-vga-gl \
  -display gtk,gl=on \
  -nic user,model=virtio-net-pci \
  -drive file=yohaku-test-disk.qcow2,if=virtio,format=qcow2 \
  -boot c
```

インストール済みシステムが起動すること、Lyで設定したパスワードを使ってログインできること、Niriと日本語入力が動作すること、sudoでユーザーのパスワードが求められることを確認します。

現在はインストーラーをLive ISOに組み込んだ段階です。ディスクへのインストールから初回起動までの一連のテストが完了するまでは、実機へのインストールに使用しないでください。
