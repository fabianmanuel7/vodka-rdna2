import type { LaunchOptions } from './types'

/** Match the desktop RX 6600, not XT, mobile, or a missing adapter name. */
export function isRx6600(gpu?: string | null): boolean {
  return !!gpu && /\brx\s*6600\b(?![\s-]*(?:xt|m|s)\b)/i.test(gpu)
}

export const amdQuality = {
  upscaler: 'fsr',
  upscaler_mode: 'quality',
  frame_generation: 'off',
  frame_generator: 'fsr',
  frame_rate: '60',
} as const

/** Save launch options before touching the game's separate settings file. */
export async function saveRx6600Launch(
  launch: Pick<LaunchOptions, 'console' | 'resolution'>,
  save: () => Promise<void>,
): Promise<void> {
  const { console: previousConsole, resolution } = launch
  launch.console = 'series-s'
  launch.resolution = '1920x1080'
  try {
    await save()
  } catch (error) {
    // Do not overwrite newer edits made while the save was in flight.
    if (launch.console === 'series-s') launch.console = previousConsole
    if (launch.resolution === '1920x1080') launch.resolution = resolution
    throw error
  }
}
