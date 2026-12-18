const CRON_FIELD_RE = /^(\*|\d+(-\d+)?)(,\s*(\*|\d+(-\d+)?))*(\/[1-9]\d*)?$/
const RRULE_FREQ_RE = /(^|;)FREQ=(MINUTELY|HOURLY|DAILY|WEEKLY|MONTHLY|YEARLY)(;|$)/i

export function getAutomationScheduleInputError(
  schedule: string,
  label = 'Invalid automation trigger.'
): string | null {
  const trimmed = schedule.trim()
  if (!trimmed) {
    return `${label} Schedule cannot be empty.`
  }
  if (trimmed.toUpperCase().startsWith('RRULE:') || trimmed.toUpperCase().includes('FREQ=')) {
    const body = trimmed.toUpperCase().startsWith('RRULE:') ? trimmed.slice(6) : trimmed
    return RRULE_FREQ_RE.test(body) ? null : `${label} Invalid RRULE schedule.`
  }
  const fields = trimmed.split(/\s+/)
  if (fields.length !== 5) {
    return `${label} Expected a 5-field cron expression or RRULE.`
  }
  for (const field of fields) {
    if (!CRON_FIELD_RE.test(field)) {
      return `${label} Invalid cron field "${field}".`
    }
  }
  return null
}
