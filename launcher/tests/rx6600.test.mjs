import { test } from 'node:test'
import assert from 'node:assert/strict'
import { amdQuality, isRx6600, saveRx6600Launch } from '../src/rx6600.ts'

test('offer the preset for the desktop RX 6600 only', () => {
  for (const gpu of ['AMD Radeon RX 6600', 'Radeon RX6600 8GB', 'amd radeon rx 6600 (TM)']) {
    assert.equal(isRx6600(gpu), true, gpu)
  }
  for (const gpu of [undefined, null, '', 'RX 6600 XT', 'RX 6600XT', 'RX 6600M', 'RX 6600 S', 'RX 66000', 'RTX 3060', 'RX 7900 XTX']) {
    assert.equal(isRx6600(gpu), false, String(gpu))
  }
})

test('preset preserves unrelated launch options and uses the existing AMD quality settings', async () => {
  const launch = { console: 'series-x', resolution: 'default', subrenderWorkers: 6, rt: 'on' }
  let saved
  await saveRx6600Launch(launch, async () => { saved = { ...launch } })
  assert.deepEqual(saved, { console: 'series-s', resolution: '1920x1080', subrenderWorkers: 6, rt: 'on' })
  assert.deepEqual(amdQuality, { upscaler: 'fsr', upscaler_mode: 'quality', frame_generator: 'fsr', frame_generation: 'off', frame_rate: '60' })
})

test('failed save restores launch options and propagates the error', async () => {
  const launch = { console: 'series-x', resolution: 'default' }
  await assert.rejects(saveRx6600Launch(launch, async () => { throw Error('disk full') }), /disk full/)
  assert.deepEqual(launch, { console: 'series-x', resolution: 'default' })
})

test('failed save preserves concurrent edits', async () => {
  const launch = { console: 'series-x', resolution: 'default' }
  await assert.rejects(saveRx6600Launch(launch, async () => {
    launch.resolution = '1280x720'
    throw Error('disk full')
  }), /disk full/)
  assert.deepEqual(launch, { console: 'series-x', resolution: '1280x720' })
})
