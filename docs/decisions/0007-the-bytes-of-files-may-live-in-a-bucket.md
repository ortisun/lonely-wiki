# 7. The bytes of files may live in a bucket

Accepted on 2026-12-23. The owner asked that the wiki be able to keep files, documents and attachments in S3, R2 and services like them.

**Before.** An image or a file was held in the database, in base64, in the same column as the text of a page ([decision 2](0002-the-database-holds-the-versions.md)). One copy of the database had everything. A wiki with many attachments made that copy large, and each megabyte of a file cost a third more in the database.

**Now.** The installation may name a bucket, with `FILES_URL`, `FILES_KEY_ID` and `FILES_SECRET`. Then the bytes of each published image and file go to the bucket, and the version in the database keeps `blob:sha256:<fingerprint>` in place of them. Without those settings nothing changes: the bytes stay in the database.

*   The bucket speaks the language of S3. That is one protocol for Amazon S3, Cloudflare R2, Backblaze B2, MinIO and others, so the wiki has one piece of code and no library of a provider. The requests are signed by `aws4fetch` 1.0.20, under the MIT license, which brings no other package.
*   A file is named by the fingerprint of its bytes: `sha256/ab/abcdef…`. The same bytes are kept once, a version never changes what another version reads, and the wiki checks what the bucket gives back against the name.
*   The wiki reads the bucket and gives the file to the browser. The browser never talks to the bucket, so the rule that opening a page asks nothing of another server still holds, a closed folder is still closed, and the bucket stays private.
*   The database is still the one source of the versions: who wrote, when, the path, the title and the links. Only the bytes moved.
*   A proposal keeps its bytes in the database until it is published. A refused proposal leaves nothing in the bucket.

**What it costs.** A copy of the database no longer has the files: the bucket needs a copy of its own, or versions of its own. The wiki never deletes from the bucket, because a version of the history may read any file, so what was saved by mistake stays there. Reading a file for the first time waits for the bucket; after that the wiki keeps up to 64 MiB of them in memory. Taking the settings away after files went to the bucket leaves those files unreadable, and the wiki says so.

**What was left out.** Sending the browser straight to the bucket with a signed address would be faster for large files. It was left out because it tells another server who reads what, and because the limit of a file in the wiki is small. A folder of the disk as a storage was left out: the database already does that work on one machine.
