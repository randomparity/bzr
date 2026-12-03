# Attachment list metadata

Issue #1028 aligns XML-RPC and Hybrid lists with the documented CLI projection.
An attachment list returns each visible attachment's existing metadata, including
flags, and omits its data key even when a server sends an unsolicited body.
Selecting only data therefore yields an empty object for each visible attachment.

The XML-RPC adapter owns the list include-fields array. Remove data from the
array and use it for both normal listing and bulk download enumeration. The
client keeps its current protocol dispatch and fallback behavior. The XML-RPC
list mapper ignores unsolicited data while the single-ID download decoder
continues to handle body data. REST continues to request its existing exclusion.
The client clears unsolicited data in list results, including REST fallback,
before callers project fields or select download IDs.

Verify the request projection, an unsolicited body in a reply, private attachment
visibility, and the downloaded file bytes. Exercise authenticated and anonymous
reads through the CLI. A server ignoring field selection can still exceed the
transport response limit before parsing.

See [ADR 0116](../../adr/0116-attachment-list-metadata.md).
