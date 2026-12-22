# Iris を Docker Compose で動かす

[English](README.en.md) | 日本語

Iris と管理コンソールの [Iris Gardener](https://github.com/pastel-biota/iris-gardener) を一緒に起動するための構成例です。

```
examples/
  compose.yml
  config/
    iris.toml                  # 設定本体
    iris.secret.toml.example   # ユーザー定義 (パスワードハッシュ) のひな形
  data/                        # 写真の保存先 (コンテナ内では /data)
    _def/tags.json             # タグの定義
    _def/README.md             # _def/ の JSON の説明
```

このディレクトリをリポジトリの外にコピーして使うのがおすすめです。ユーザーのハッシュや写真がリポジトリ内に溜まらずに済みます。
`compose.yml` の `build: ..` は、このリポジトリから Iris をビルドする場合にだけ使われます。

## はじめて起動する

```sh
# 1. ユーザー定義のファイルを用意する
cp config/iris.secret.toml.example config/iris.secret.toml

# 2. ユーザーを作る (パスワードを 2 回聞かれます)
docker compose run --rm iris user --name admin --write-to-file /config/iris.secret.toml

# 3. 起動する
docker compose up -d
```

- Iris: http://localhost:8080 (API ドキュメントは http://localhost:8080/docs)
- Iris Gardener: http://localhost:5174 (ログイン画面で Iris の URL に `http://localhost:8080` を入力)

### 管理者にする

手順 2 で作ったユーザーは一般ユーザーです。持ち主のアカウントにするには、`config/iris.secret.toml` に追記された節の 2 つの値を `true` に変えて、Iris を再起動してください。

```toml
[auth.entities.admin.user]
name = "admin"
password = "$2b$12$..."
has_full_image_access = true   # ホワイトリストに関係なく、すべての写真を見られる
administrator = true           # ホワイトリストの操作など、管理用の API を使える
```

```sh
docker compose restart iris
```

### ファイルの所有者

Iris のコンテナは UID / GID 1000 で動き、`config/` と `data/` に書き込みます。ホストのユーザーが 1000 以外なら、`.env` に指定してください。

```sh
echo "IRIS_UID=$(id -u)" >> .env
echo "IRIS_GID=$(id -g)" >> .env
```

## 設定

`config/iris.toml` に各項目の説明があります。よく変えるものは次のとおりです。

- `host`: セッション Cookie のドメイン。Iris にアクセスするときのホスト名にします。
- `ingest.cors_origin`: ブラウザから API を呼ぶクライアントの origin。Iris Gardener を別の URL で開くときや、公開サイト ([Iridescence](https://github.com/pastel-biota/iridescence) など) を立てるときは、その origin を追加します。
- `image.sizes`: 背景処理で作られるリサイズ画像。Iris Gardener は `icon` と `thumbnail` を使います。

設定ファイルの変更は Iris の再起動で反映されます。

## タグ

使えるタグは `data/_def/tags.json` で定義します。タグはグループに属し、写真には `グループ:タグ` の形で付きます。

```json
{
  "_v": "v1",
  "groups": {
    "<グループ名>": {
      "display": "<表示名>",
      "tags": {
        "<タグ名>": { "display": "<表示名>" }
      }
    }
  }
}
```

グループやタグには `annotations` で任意の値を持たせられます。クライアントが表示の制御に使うためのもので、Iris 自身は解釈しません。

保存すると、Iris を再起動しなくても数秒で反映されます。詳しくは [`data/_def/README.md`](data/_def/README.md) を見てください。

## データについて

`data/` の中身が正本です。写真ごとの `*-meta.json`、`_def/tags.json`、`_def/whitelist.json` を直接編集すると、数秒後に Iris の索引 (`data/db.sqlite`) に反映されます。`db.sqlite` は消しても、次の起動時にファイルから作り直されます。

バックアップは `config/` と `data/` を丸ごとコピーすれば足ります。

## バージョンを固定する

既定では最新のリリース (`latest`) を使います。固定するには `.env` に書きます。

```sh
echo "IRIS_VERSION=v4.2.0" >> .env
```

リリース前の版を使いたいときは、このリポジトリから Iris をビルドできます。

```sh
docker compose build iris
```
