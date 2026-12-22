# `_def/`

This directory holds the definitions Iris reads besides the photos themselves.

**When you edit and save a JSON file here, Iris loads it automatically. You do not need to restart Iris.**

| File | What it defines |
| --- | --- |
| `tags.json` | The tag groups and tags that can be attached to photos |
| `whitelist.json` | Which photos each user can see. It does not exist at first. |

## `tags.json`

The tag definitions. See "Tags" in [README.en.md](../../README.en.md) for the format.

- The change shows up in `GET /tags` within a few seconds of saving (Iris waits about 3 seconds for edits to settle).
- Save over the existing file. Replacing it by renaming another file into place (for example with `mv`, or an editor that saves that way) may not be picked up; Iris then logs an `Unknown event` warning. If that happens, restart Iris to load the file.
- While the JSON is broken, Iris keeps using the previous definition. Fix it and save again, and the change is picked up.
  Iris reports no error for a broken file, neither in the API nor in the logs. **If your change does not show up, check the JSON syntax first** (for example with `jq . tags.json`).

## `whitelist.json`

The photos each user can see, for users that do not have `has_full_image_access`. The file does not exist until you create it; a missing file means no user has any photos whitelisted. The whitelist API only edits users that are already listed here, so add the user to this file first (with an empty `pics` if you like).

```json
{
  "_v": "v1",
  "entities": {
    "<user name>": {
      "type": "select",
      "pics": ["<photo ID>", "<photo ID>"]
    }
  }
}
```

- `<user name>` is the name of the user in `config/iris.secret.toml` (`[auth.entities.<user name>]`).
- A photo ID looks like `202612-01J...` (year and month, then a ULID): the same ID the API uses for the photo.

It is watched in the same way as `tags.json`, so saving it should take effect without a restart. This has not been checked as thoroughly as `tags.json`.

## Deleting a file

Deleting a file is not picked up automatically. Iris only logs a warning. To apply a deletion, stop Iris, delete `data/db.sqlite`, and start Iris again: the index is rebuilt from the files.
