import {
	fauxAssistantMessage,
	fauxProvider,
	fauxText,
	fauxThinking,
	fauxToolCall,
} from "@earendil-works/pi-ai";
import {
	createAgentSession,
	createCodemodeExtension,
	DefaultResourceLoader,
	ModelRuntime,
	SessionManager,
	SettingsManager,
} from "@earendil-works/pi-coding-agent";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createComputerUseLinuxExtension } from "../extension/index.ts";

const ENABLED = ["list_windows", "screenshot"];

/** Messages as a provider sees them, without timestamps. */
function snapshot(messages: readonly unknown[]): string[] {
	return messages.map((message) =>
		JSON.stringify(message, (key, value) =>
			key === "timestamp" || key === "durationMs" ? undefined : value,
		),
	);
}

/** The first message a request changed from the request before it. */
function firstChange(requests: readonly string[][]) {
	for (let request = 1; request < requests.length; request += 1) {
		const before = requests[request - 1];
		const after = requests[request];
		for (let index = 0; index < before.length; index += 1) {
			if (after[index] !== before[index]) {
				return {
					request,
					index,
					before: before[index].slice(0, 200),
					after: after[index]?.slice(0, 200),
				};
			}
		}
	}
	return undefined;
}

class FakeMcpClient {
	async callTool() {
		return { content: [{ type: "text", text: "windows listed" }] };
	}

	async close() {}
}

describe("Pi codemode only mode", () => {
	let tempDir: string | undefined;

	afterEach(() => {
		vi.unstubAllEnvs();
		if (tempDir && existsSync(tempDir)) {
			rmSync(tempDir, { recursive: true, force: true });
		}
		tempDir = undefined;
	});

	// Anthropic binds a thinking block to the request prefix it was generated with
	// and drops it when a later request changes that prefix (#557).
	it("keeps the request prefix stable after enabling tools from a script", async () => {
		tempDir = mkdtempSync(join(tmpdir(), "computer-use-linux-pi-codemode-"));
		const agentDir = join(tempDir, "agent");
		vi.stubEnv("PI_CODING_AGENT_DIR", agentDir);

		const settingsManager = SettingsManager.inMemory({
			defaultTools: ["+codemode"],
			codemode: { mode: "only" },
		});
		const resourceLoader = new DefaultResourceLoader({
			cwd: tempDir,
			agentDir,
			settingsManager,
			noExtensions: true,
			noSkills: true,
			noContextFiles: true,
			noPromptTemplates: true,
			noThemes: true,
			extensionFactories: [
				createCodemodeExtension({ models: false }),
				createComputerUseLinuxExtension({
					findBinary: () => ({ binaryPath: "/nonexistent", env: {} }),
					loadClientModule: () => ({ ComputerUseMcpClient: FakeMcpClient as never }),
				}),
			],
		});
		await resourceLoader.reload();

		const faux = fauxProvider({
			models: [{ id: "faux-thinking", reasoning: true }],
		});
		const modelRuntime = await ModelRuntime.create({
			authPath: join(tempDir, "auth.json"),
			modelsPath: null,
			refreshOnCreate: false,
		});
		modelRuntime.registerNativeProvider(faux.provider);

		const requests: string[][] = [];
		const respond =
			(...content: Parameters<typeof fauxAssistantMessage>[0][]) =>
			(context: { messages: readonly unknown[] }) => {
				requests.push(snapshot(context.messages));
				return fauxAssistantMessage(content.flat() as never, {
					stopReason: content.flat().some((block) => (block as { type: string }).type === "toolCall")
						? "toolUse"
						: "stop",
				});
			};
		faux.setResponses([
			respond([
				fauxThinking("enable the desktop tools"),
				fauxToolCall(
					"codemode",
					{
						code: `await tools.computer_use_linux_tools({ tools: ${JSON.stringify(ENABLED)} });`,
					},
					{ id: "enable" },
				),
			]),
			respond([
				fauxThinking("thinking after the tools were enabled"),
				fauxToolCall(
					"codemode",
					{
						code: "const r = await tools.computer_use_linux_list_windows({}); return [r.text, 17 * 31].join(' ');",
					},
					{ id: "call" },
				),
			]),
			respond([fauxThinking("answer"), fauxText("527")]),
			respond([fauxText("19499")]),
		]);

		const { session } = await createAgentSession({
			cwd: tempDir,
			agentDir,
			model: faux.getModel(),
			thinkingLevel: "high",
			modelRuntime,
			settingsManager,
			sessionManager: SessionManager.inMemory(),
			resourceLoader,
		});
		try {
			await session.bindExtensions({ onError: () => {} });
			expect(session.getActiveToolNames()).toContain("codemode");

			await session.prompt("Enable the desktop tools, then compute 17 * 31.");
			expect(session.getActiveToolNames()).toEqual(
				expect.arrayContaining(ENABLED.map((name) => `computer_use_linux_${name}`)),
			);
			await session.prompt("Multiply your last answer by 37.");

			expect(requests).toHaveLength(4);
			// The script called an enabled tool in the prompt that enabled it.
			expect(requests[2].at(-1)).toContain("windows listed 527");
			// Each request extends the one before it; nothing already sent changes.
			expect(firstChange(requests)).toBeUndefined();
		} finally {
			session.dispose();
		}
	});
});
