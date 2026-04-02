/**
 * Unit tests for PolicyEditor component.
 * API client is fully mocked; no running services required.
 */

import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { PolicyEditor } from './PolicyEditor'
import * as client from '../api/client'
import type { FilterRule } from '../types'

// ── Fixtures ──────────────────────────────────────────────────────────────────

const RULE_SOCIAL: FilterRule = {
  id: 1, name: 'Block social', category: 'social',
  domains: ['tiktok.com', 'instagram.com'], action: 'block',
  enabled: true, updated_at: '2025-01-01T00:00:00Z',
}

const RULE_GAMING: FilterRule = {
  id: 2, name: 'Flag gaming', category: 'gaming',
  domains: ['roblox.com'], action: 'flag',
  enabled: false, updated_at: '2025-01-02T00:00:00Z',
}

// ── Mock API ──────────────────────────────────────────────────────────────────

vi.mock('../api/client', () => ({
  getPolicies:    vi.fn(),
  createPolicy:   vi.fn(),
  updatePolicy:   vi.fn(),
  deletePolicy:   vi.fn(),
}))

const mockGet    = vi.mocked(client.getPolicies)
const mockCreate = vi.mocked(client.createPolicy)
const mockUpdate = vi.mocked(client.updatePolicy)
const mockDelete = vi.mocked(client.deletePolicy)

beforeEach(() => vi.clearAllMocks())

// ── Tests ─────────────────────────────────────────────────────────────────────

describe('PolicyEditor', () => {

  it('shows loading then renders rules', async () => {
    mockGet.mockResolvedValue([RULE_SOCIAL, RULE_GAMING])
    render(<PolicyEditor />)
    expect(screen.getByText(/loading/i)).toBeInTheDocument()
    await waitFor(() => expect(screen.getByText('Block social')).toBeInTheDocument())
    expect(screen.getByText('Flag gaming')).toBeInTheDocument()
  })

  it('shows empty state when no rules', async () => {
    mockGet.mockResolvedValue([])
    render(<PolicyEditor />)
    await waitFor(() => expect(screen.getByText(/no rules configured/i)).toBeInTheDocument())
  })

  it('renders action labels correctly', async () => {
    mockGet.mockResolvedValue([RULE_SOCIAL, RULE_GAMING])
    render(<PolicyEditor />)
    await waitFor(() => {
      expect(screen.getByText('block')).toBeInTheDocument()
      expect(screen.getByText('flag')).toBeInTheDocument()
    })
  })

  it('creates a new rule on form submission', async () => {
    const user = userEvent.setup()
    mockGet.mockResolvedValue([])
    const newRule: FilterRule = {
      id: 3, name: 'Block gambling', category: 'gambling',
      domains: ['bet365.com'], action: 'block', enabled: true,
      updated_at: '2025-01-03T00:00:00Z',
    }
    mockCreate.mockResolvedValue(newRule)

    render(<PolicyEditor />)
    await waitFor(() => screen.getByText(/new rule/i))

    await user.type(screen.getByPlaceholderText(/block social media/i), 'Block gambling')
    await user.type(screen.getByPlaceholderText(/tiktok\.com/i), 'bet365.com')
    await user.click(screen.getByRole('button', { name: /create rule/i }))

    await waitFor(() => {
      expect(mockCreate).toHaveBeenCalledWith(
        expect.objectContaining({ name: 'Block gambling', domains: ['bet365.com'] })
      )
      expect(screen.getByText('Block gambling')).toBeInTheDocument()
      expect(screen.getByText(/created/i)).toBeInTheDocument()
    })
  })

  it('shows error when required fields are missing', async () => {
    const user = userEvent.setup()
    mockGet.mockResolvedValue([])
    render(<PolicyEditor />)
    await waitFor(() => screen.getByRole('button', { name: /create rule/i }))

    await user.click(screen.getByRole('button', { name: /create rule/i }))
    await waitFor(() =>
      expect(screen.getByRole('alert')).toHaveTextContent(/name and at least one domain/i)
    )
  })

  it('toggles enabled state', async () => {
    const user = userEvent.setup()
    mockGet.mockResolvedValue([RULE_SOCIAL])
    mockUpdate.mockResolvedValue({ ...RULE_SOCIAL, enabled: false })

    render(<PolicyEditor />)
    await waitFor(() => screen.getByLabelText(/disable/i))
    await user.click(screen.getByLabelText(/disable/i))

    await waitFor(() => {
      expect(mockUpdate).toHaveBeenCalledWith(1, { enabled: false })
      expect(screen.getByText(/disabled/i)).toBeInTheDocument()
    })
  })

  it('deletes a rule and removes it from the table', async () => {
    const user = userEvent.setup()
    mockGet.mockResolvedValue([RULE_SOCIAL])
    mockDelete.mockResolvedValue(undefined)

    render(<PolicyEditor />)
    await waitFor(() => screen.getByRole('button', { name: /delete/i }))
    await user.click(screen.getByRole('button', { name: /delete/i }))

    await waitFor(() => {
      expect(mockDelete).toHaveBeenCalledWith(1)
      expect(screen.queryByText('Block social')).not.toBeInTheDocument()
      expect(screen.getByText(/deleted/i)).toBeInTheDocument()
    })
  })

  it('shows error banner on API failure', async () => {
    const user = userEvent.setup()
    mockGet.mockResolvedValue([RULE_SOCIAL])
    mockDelete.mockRejectedValue(new Error('Network error'))

    render(<PolicyEditor />)
    await waitFor(() => screen.getByRole('button', { name: /delete/i }))
    await user.click(screen.getByRole('button', { name: /delete/i }))

    await waitFor(() =>
      expect(screen.getByRole('alert')).toHaveTextContent(/failed to delete/i)
    )
  })

})
