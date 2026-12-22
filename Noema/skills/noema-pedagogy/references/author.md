Use build (compact make) with project. Add video=true for MP4. Choose one form per chapter.
- Curve {"plot":"x^2","sweep":[0,2],"expect":4}. Plot can be [x(t),y(t)]. Add at for a secant with offset sweep. Expect checks final y or slope.
- Native {"kind":"rotation","turns":2,"seconds":3,"checks":[[0,"re",1,1e-9]]}. Checks are [second,metric,target,tolerance].
- Surface heights and image pixels accept samples or {"expr":"x*x-y*y","x":[-1,1],"y":[-1,1]} on the original grid. Both axes default to [-1,1]. Use x,y,pi.
- DSL {"path":"a.noema","plan":true} loads a.plan.json. Pass directly to build/make or inside chapters. Inline source accepts a plan object.
Use project.chapters with ids for a sequence. {"id":"b","from":"a","set":{"caption":"Again"}} copies an earlier chapter and its checks.
Fork via patch (compact edit) with job_id and changes keyed by chapter, e.g. {"changes":{"a":{"seconds":4},"dsl":[["old","new"]]}}. Each unique match uses the original DSL.
Use status (compact inspect) with job_id and chapter for a focused result. Check failures and unverified counts. Request images separately.
