# Fast internal review

Read the single returned image when present. A repeated draft or a change with no visual work can return only a summary. `changed` lists up to eight affected IDs. A failure takes priority. Fix the grouped issues together. Check `included_at_y` on zoom or preflight entries. Those details already appear at that row in the same image. `supplement` lists chapter, frame and pixel rectangle. Request only unresolved details. No page sign-off is required.

For a local review use draft -o sheet.png to combine up to 20 cached rows. Inline overviews show up to three rows. A plain chapter reads its cached strip. Opening and closing samples bracket a ranked interior sample. Additional slots prioritize author focus, visibility and camera risks. DSL events include visibility changes, transitions, turns and crossings. The first custom draw records up to 12 distinct f.progress intervals. Spare slots cover up to three unsampled transitions. Declare other critical times with focus and independent checks. A strip is sampled evidence. Follow up on unresolved [warnings](preflight.md) and unshown focus only.

Include known shots in `draft` or `edit`. Batch further details into one `inspect`. Use the same shots array for each.

    {"job_id":"…","shots":[{"chapter":"a","at":[0.5,1],"metrics":["x","y"]},{"chapter":"b","at":[0.4],"crop":[80,40,488,488]}]}

- For draft measurements request up to eight names per entry. Read tiles[].metrics. An unknown name yields available keys. Omit metrics on delivery. `inspect` also accepts api topics or method names in the same request.
- `preview_error` preserves the job. Correct just the selection via inspect or local preview. With `shots_pending` wait in the same connection. An explicit new selection overrides the pending one. After reconnecting, include the shots again.
- Use 1–6 entries, up to three chapter-local seconds per entry in [0,duration), six tiles total. Omit at for opening, middle and end. Crop is [x,y,width,height] in delivery pixels. The sheet must fit 1440 × 900. Read tiles in request order. Repeated displayed frames share work.
- In `shots`, use `"at":[0.5,{"frame":16}]` for chapter seconds and exact zero-based chapter frames. Use frame IDs for neighbors. Rounded seconds can select the preceding frame.
- For just one chapter use `{"job_id":"…","chapter":"a","at":[1],"crop":[100,20,320,180]}` to include available source metrics. Keep shots separate from chapter, at, crop, offset or action.
- For an explicit multi-chapter audit, pass a single local `--shots` list with `-o sheet.png`. This accepts longer time lists, up to 60 tiles in 1440 × 4500. Check returned frame IDs. One output image covers all requested groups. Repeated frames share work. The ordinary response remains small.
- Precision requests on a draft use the source. Matching native 400 × 225 tiles may come from verified proof data. Crops and larger samples always use original pixels. On a successful delivery they decode the verified MP4 and use global movie frame numbers. Crops stay at native resolution. Inspect small text and thin lines this way. Cached strips cannot prove fine detail.
- Local draft or preview accepts `--shots 'JSON_ARRAY'` or `--chapter a --at 1,2 --crop 80,40,360,200`. Use `noema ai-preview DELIVERY_DIR --shots 'JSON_ARRAY' -o view.png` for the encoded file. Keep output outside the immutable job. Open only the image reported by this call.
- For long jobs use finish with wait_seconds up to 120. Wait on a queued or running ID via inspect. Resume interrupted MCP jobs with action resume. Cancel with action cancel.
- With next=deliver return the video directly. For next=review check warnings, review and any missing or consistency-only evidence. Use the attached image or local review_image first. image_frames lists global frames from top to bottom. Local difference pairs show proof then decoded pixels side by side. Target only unresolved intervals. Revise draft_id for real defects.
