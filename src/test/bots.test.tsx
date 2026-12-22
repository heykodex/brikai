import { act, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import App from '../App'
import { createMockApi } from '../api/mock'

const fresh = (o = {}) => createMockApi({ tick: 0, signedIn: true, ...o })
const nav = (name: string) => screen.findByRole('button', { name })

async function makeBot(user: ReturnType<typeof userEvent.setup>, name: string, speciality = '') {
  await user.click(await nav('Bots'))
  await user.click(await screen.findByRole('button', { name: /Make a bot/ }))
  await user.type(await screen.findByLabelText('Name'), name)
  if (speciality) await user.type(screen.getByLabelText('Speciality'), speciality)
  await user.click(screen.getByRole('button', { name: 'Make bot' }))
}

describe('bots', () => {
  it('starts with Kodex, who does everything', async () => {
    const user = userEvent.setup()
    render(<App api={fresh()} />)
    await user.click(await nav('Bots'))
    const row = await screen.findByRole('listitem', { name: 'Kodex' })
    expect(within(row).getByText('Does everything.')).toBeInTheDocument()
    expect(screen.getByText(/separate from the agent that edits your game/i)).toBeInTheDocument()
  })

  it('makes a bot with a name and speciality and selects it', async () => {
    const user = userEvent.setup()
    render(<App api={fresh()} />)
    await makeBot(user, 'Pixel', 'Roblox GUI only')
    const row = await screen.findByRole('listitem', { name: 'Pixel' })
    expect(within(row).getByText('Roblox GUI only')).toBeInTheDocument()
    expect(within(row).getByText('Selected')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: /Selected bot: Pixel/ })).toBeInTheDocument()
  })

  it('refuses a duplicate name and an empty one', async () => {
    const user = userEvent.setup()
    render(<App api={fresh()} />)
    await user.click(await nav('Bots'))
    await user.click(await screen.findByRole('button', { name: /Make a bot/ }))
    expect(screen.getByRole('button', { name: 'Make bot' })).toBeDisabled()
    await user.type(screen.getByLabelText('Name'), 'kodex')
    await user.click(screen.getByRole('button', { name: 'Make bot' }))
    expect(await screen.findByRole('alert')).toHaveTextContent(/already have a bot with that name/i)
  })

  it('lets Kodex change only its picture and never be deleted', async () => {
    const user = userEvent.setup()
    render(<App api={fresh()} />)
    await user.click(await nav('Bots'))
    await user.click(await screen.findByRole('button', { name: 'Edit Kodex' }))
    expect(screen.getByLabelText('Name')).toBeDisabled()
    expect(screen.getByLabelText('Speciality')).toBeDisabled()
    expect(screen.queryByRole('button', { name: 'Delete' })).not.toBeInTheDocument()
    expect(screen.getByText(/keeps its name/i)).toBeInTheDocument()
  })

  it('starts a chat with a bot that knows its job', async () => {
    const user = userEvent.setup()
    render(<App api={fresh()} />)
    await makeBot(user, 'Pixel', 'Roblox GUI only')
    await user.click(await screen.findByRole('button', { name: 'New chat with Pixel' }))
    expect(await screen.findByRole('heading', { name: 'What should Pixel work on?' })).toBeInTheDocument()
    await user.type(screen.getByLabelText('Message'), 'Make a health bar{Enter}')
    expect(await screen.findByText('Pixel', { selector: 'strong' })).toBeInTheDocument()
    expect(screen.getByText(/with Pixel/)).toBeInTheDocument()
  })

  it('keeps each bot\'s memory separate', async () => {
    const user = userEvent.setup()
    render(<App api={fresh({ demo: true })} />)
    await user.click(await nav('Bots'))
    await user.click(await screen.findByRole('button', { name: "Pixel's memory" }))
    expect(await screen.findByText('Coin Rush uses a dark HUD with white text.')).toBeInTheDocument()
    expect(screen.queryByText('I write strict-typed Luau.')).not.toBeInTheDocument()
    await user.click(await nav('Bots'))
    await user.click(await screen.findByRole('button', { name: "Kodex's memory" }))
    expect(await screen.findByText('I write strict-typed Luau.')).toBeInTheDocument()
    expect(screen.queryByText('Coin Rush uses a dark HUD with white text.')).not.toBeInTheDocument()
  })

  it('deletes a bot after confirmation and keeps its chats under Kodex', async () => {
    const user = userEvent.setup()
    render(<App api={fresh({ demo: true })} />)
    await user.click(await nav('Bots'))
    const pixel = await screen.findByRole('listitem', { name: 'Pixel' })
    expect(within(pixel).getByText('1 chat')).toBeInTheDocument()
    await user.click(within(pixel).getByRole('button', { name: 'Edit Pixel' }))
    await user.click(screen.getByRole('button', { name: 'Delete' }))
    expect(screen.getByText(/Its memory is deleted. Its chats are kept and move to Kodex/)).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Delete bot' }))
    await waitFor(() => expect(screen.queryByRole('listitem', { name: 'Pixel' })).not.toBeInTheDocument())
    expect(within(screen.getByRole('listitem', { name: 'Kodex' })).getByText('4 chats')).toBeInTheDocument()
  })
})

describe('bots working at the same time', () => {
  it('lets two bots answer together, and shows which chats are busy', async () => {
    const user = userEvent.setup()
    const api = fresh({ demo: true })
    const real = api.sendMessage.bind(api)
    const gates = new Map<string, () => void>()
    api.sendMessage = (id, text, onDelta, onStep) => new Promise((resolve, reject) => { gates.set(text, () => real(id, text, onDelta, onStep).then(resolve, reject)) })
    render(<App api={api} />)

    await user.click(await nav('New chat'))
    await user.type(await screen.findByLabelText('Message'), 'first job{Enter}')
    await waitFor(() => expect(gates.has('first job')).toBe(true))
    expect(await screen.findByRole('button', { name: /Selected bot: Kodex/ })).toHaveTextContent('1 working')

    await user.click(await nav('Bots'))
    await user.click(await screen.findByRole('button', { name: 'New chat with Pixel' }))
    await user.type(await screen.findByLabelText('Message'), 'second job{Enter}')
    await waitFor(() => expect(gates.has('second job')).toBe(true))

    await user.click(await nav('Bots'))
    expect(await screen.findByText('2 bots are working now.')).toBeInTheDocument()
    expect(screen.getAllByText('Working')).toHaveLength(2)

    await act(async () => { gates.get('first job')!(); gates.get('second job')!() })
    await waitFor(() => expect(screen.queryByText(/bots are working now/)).not.toBeInTheDocument())
    expect(screen.queryByText('Working')).not.toBeInTheDocument()
  })

  it('does not lose a finished answer when the person looks at another chat meanwhile', async () => {
    const user = userEvent.setup()
    const api = fresh({ demo: true })
    const real = api.sendMessage.bind(api)
    let release: () => void = () => {}
    api.sendMessage = (id, text, onDelta, onStep) => new Promise((resolve, reject) => { release = () => real(id, text, onDelta, onStep).then(resolve, reject) })
    render(<App api={api} />)

    await user.type(await screen.findByLabelText('Message'), 'keep going{Enter}')
    await user.click(await screen.findByRole('button', { name: 'DataStore for player inventory' }))
    expect(await screen.findByRole('heading', { name: 'DataStore for player inventory' })).toBeInTheDocument()
    await act(async () => release())
    await user.click(await screen.findByRole('button', { name: 'Fix coin counting' }))
    expect(await screen.findAllByText(/You asked: keep going/)).not.toHaveLength(0)
    expect(screen.getAllByText('keep going')).toHaveLength(1)
  })

  it('does not let the same chat answer twice at once', async () => {
    const user = userEvent.setup()
    const api = fresh()
    api.sendMessage = () => new Promise(() => {})
    render(<App api={api} />)
    await user.type(await screen.findByLabelText('Message'), 'hello{Enter}')
    expect(await screen.findByRole('button', { name: 'Stop' })).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Send' })).not.toBeInTheDocument()
  })
})

describe('Token Usage', () => {
  it('shows what Google counted, per day, bot and model', async () => {
    const user = userEvent.setup()
    render(<App api={fresh({ demo: true })} />)
    await user.click(await nav('Token Usage'))
    expect(await screen.findByRole('heading', { name: 'Token Usage' })).toBeInTheDocument()
    expect(await screen.findByText('All tokens')).toBeInTheDocument()
    for (const label of ['Input', 'Output', 'Thinking']) expect(screen.getByText(label)).toBeInTheDocument()
    expect(screen.getByText(/They are not a bill/)).toBeInTheDocument()
    expect(screen.getByRole('img', { name: /Tokens per day over the last 7 days/ })).toBeInTheDocument()
    const byBot = screen.getByRole('heading', { name: 'By bot' }).parentElement!
    expect(within(byBot).getByText('Kodex')).toBeInTheDocument()
    expect(screen.getByRole('heading', { name: 'By model' }).parentElement).toHaveTextContent('gemini-2.5-flash')
  })

  it('widens the range', async () => {
    const user = userEvent.setup()
    render(<App api={fresh({ demo: true })} />)
    await user.click(await nav('Token Usage'))
    const week = await screen.findByText(/in \d+ requests?/)
    await user.click(screen.getByRole('button', { name: '30 days' }))
    expect(await screen.findByRole('img', { name: /last 30 days/ })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: '30 days' })).toHaveAttribute('aria-pressed', 'true')
    expect(week).toBeDefined()
  })

  it('says so plainly when nothing has been used yet', async () => {
    const user = userEvent.setup()
    render(<App api={fresh()} />)
    await user.click(await nav('Token Usage'))
    expect(await screen.findByText('No usage in the last 7 days.')).toBeInTheDocument()
  })

  it('counts a reply after it is sent', async () => {
    const user = userEvent.setup()
    render(<App api={fresh()} />)
    await user.type(await screen.findByLabelText('Message'), 'count me{Enter}')
    await screen.findByText(/You asked: count me/)
    await user.click(await nav('Token Usage'))
    expect(await screen.findByText(/in 1 request/)).toBeInTheDocument()
  })

  it('clears the history only after confirmation', async () => {
    const user = userEvent.setup()
    render(<App api={fresh({ demo: true })} />)
    await user.click(await nav('Token Usage'))
    await user.click(await screen.findByRole('button', { name: 'Clear usage history' }))
    expect(screen.getByText(/Your chats and memory stay/)).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Cancel' }))
    expect(await screen.findByText('All tokens')).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Clear usage history' }))
    await user.click(screen.getByRole('button', { name: 'Clear usage' }))
    expect(await screen.findByText('No usage in the last 7 days.')).toBeInTheDocument()
  })
})

describe('Context Usage', () => {
  it('shows how full the open chat is and what fills it', async () => {
    const user = userEvent.setup()
    render(<App api={fresh({ demo: true })} />)
    await user.click(await nav('Context Usage'))
    expect(await screen.findByRole('heading', { name: 'Context Usage' })).toBeInTheDocument()
    expect(await screen.findByLabelText('Chat')).toHaveDisplayValue('Fix coin counting')
    const table = await screen.findByRole('table', { name: /What the next request is made of/ })
    for (const part of ['Instructions', "Kodex's memory", 'Files', 'Conversation']) expect(within(table).getByText(part)).toBeInTheDocument()
    expect(screen.getByText(/Under 0\.1% full|0\.\d% full/)).toBeInTheDocument()
    expect(screen.getByText(/of the 1,048,576 this model accepts/)).toBeInTheDocument()
    expect(screen.getByText(/Google counted 3,180 tokens going in/)).toBeInTheDocument()
    expect(screen.getByText('CoinService.server.luau')).toBeInTheDocument()
    expect(screen.getByText(/estimates at about four characters to a token/i)).toBeInTheDocument()
  })

  it('switches to another chat and shows that bot\'s memory', async () => {
    const user = userEvent.setup()
    render(<App api={fresh({ demo: true })} />)
    await user.click(await nav('Context Usage'))
    await user.selectOptions(await screen.findByLabelText('Chat'), 'Tween a door open')
    expect(await screen.findByText("Pixel's memory")).toBeInTheDocument()
    expect(screen.getByText(/No reply in this chat yet/)).toBeInTheDocument()
  })

  it('warns when the chat is nearly full', async () => {
    const user = userEvent.setup()
    const api = fresh({ demo: true })
    const real = api.contextReport.bind(api)
    api.contextReport = async (id) => ({ ...(await real(id)), lastUsage: { prompt: 900_000, output: 100, thoughts: 0 } })
    render(<App api={api} />)
    await user.click(await nav('Context Usage'))
    expect(await screen.findByRole('status')).toHaveTextContent(/nearly full/)
  })

  it('says what to do when there are no chats yet', async () => {
    const user = userEvent.setup()
    render(<App api={fresh()} />)
    await user.click(await nav('Context Usage'))
    expect(await screen.findByText(/Start a chat and its context shows up here/)).toBeInTheDocument()
  })
})
