# Multi-chapter authoring

In Noema 0.3.0-dev.2, send this to `make` on the [compact MCP server](../README.md#connect-an-ai-agent) or to `build` on the full server.

```json
{
  "project": {
    "require_evidence": true,
    "chapters": [
      {"id":"a","kind":"rotation","seconds":3,"checks":[[0,"re",1,1e-9]]},
      {"id":"b","from":"a","set":{"turns":2}},
      {"id":"curve","plot":"x^2","sweep":[0,2],"expect":4}
    ]
  }
}
```

Chapter `b` copies the resolved chapter and its checks. Later edits to `a` leave the copy intact. Each check gives a time in seconds, a metric, a target and an absolute tolerance. For surface heights or image pixels, use a formula such as `{"expr":"(x+y)/2","x":[0,1],"y":[0,1]}` to sample a regular grid.

Send `{"job_id":"JOB","changes":{"a":{"seconds":4},"b":{"turns":3}}}` to `edit` or `patch`, replacing `JOB` with the returned identifier. The result is a new job. Pass its ID and `"chapter":"b"` to `inspect` or `status` for a focused review.

[Authoring reference](../skills/noema-pedagogy/references/author.md) · [Production guide](production.md)
