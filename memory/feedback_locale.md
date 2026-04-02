---
name: Language and timezone
description: Locale and timestamp conventions for this project
type: feedback
---

Use Professional Australian English throughout all writing. Timestamps displayed to users must use Australia/Sydney timezone (AEDT/AEST).

**Why:** User explicitly requested Australian English and Sydney/Melbourne time targeting.

**How to apply:** All prose, comments, and documentation use Australian English spelling and conventions. Any toLocaleTimeString or date formatting calls must include timeZone: 'Australia/Sydney'.
