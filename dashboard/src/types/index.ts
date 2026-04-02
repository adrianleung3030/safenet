/** Possible rule actions; mirrors Rust RuleAction. */
export type RuleAction = 'allow' | 'block' | 'inspect' | 'flag'

/** Content category; mirrors Rust ContentCategory. */
export type ContentCategory =
  | 'adult' | 'self_harm' | 'cyberbullying' | 'violence'
  | 'gambling' | 'social' | 'gaming' | 'streaming'
  | 'education' | 'news' | 'shopping' | 'unknown'

/** Alert severity. */
export type AlertSeverity = 'low' | 'medium' | 'high' | 'critical'

/** A filter rule managed by the policy editor. */
export interface FilterRule {
  id:         number
  name:       string
  category:   ContentCategory
  domains:    string[]
  action:     RuleAction
  enabled:    boolean
  updated_at: string
}

export interface FilterRuleCreate {
  name:     string
  category: ContentCategory
  domains:  string[]
  action:   RuleAction
  enabled:  boolean
}

export interface FilterRuleUpdate {
  name?:     string
  category?: ContentCategory
  domains?:  string[]
  action?:   RuleAction
  enabled?:  boolean
}

/** A network activity event from the agent. */
export interface ActivityEvent {
  id:            string
  student_id:    string
  hostname:      string
  url:           string | null
  protocol:      'http' | 'https' | 'tcp'
  dest_port:     number
  action:        RuleAction
  matched_rule:  string | null
  category:      ContentCategory | null
  confidence:    number | null
  tls_inspected: boolean
  timestamp:     string
  duration_ms:   number | null
}

/** A high-risk content alert. */
export interface Alert {
  id:          string
  student_id:  string
  severity:    AlertSeverity
  category:    ContentCategory
  hostname:    string
  url:         string | null
  reason:      string
  confidence:  number
  reviewed:    boolean
  reviewed_by: string | null
  timestamp:   string
}

/** Dashboard summary statistics. */
export interface ActivitySummary {
  total:       number
  allowed:     number
  blocked:     number
  flagged:     number
  inspected:   number
  top_blocked: Array<{ hostname: string; count: number }>
}
