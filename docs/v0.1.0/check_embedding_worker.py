"""Local ONNX process lifecycle experiment. Synthetic table, not BGE-M3."""
import asyncio
import json
import sys
from pathlib import Path


def worker():
    import numpy as np
    import onnxruntime as ort
    from onnx import TensorProto, helper, numpy_helper

    ort.disable_telemetry_events()
    # A tiny embedding lookup lets this test run entirely offline.
    table = numpy_helper.from_array(np.eye(4, dtype=np.float32), "table")
    graph = helper.make_graph(
        [helper.make_node("Gather", ["table", "ids"], ["vectors"])],
        "fixture", [helper.make_tensor_value_info("ids", TensorProto.INT64, ["batch"])],
        [helper.make_tensor_value_info("vectors", TensorProto.FLOAT, ["batch", 4])],
        [table],
    )
    model = helper.make_model(graph, opset_imports=[helper.make_opsetid("", 17)], ir_version=8)
    options = ort.SessionOptions()
    options.intra_op_num_threads = 1
    session = ort.InferenceSession(model.SerializeToString(), options,
                                   providers=["CPUExecutionProvider"])
    for line in sys.stdin:
        ids = np.asarray(json.loads(line), dtype=np.int64)
        vectors = session.run(["vectors"], {"ids": ids})[0]
        print(json.dumps(vectors.tolist()), flush=True)


class Manager:
    """One supervisor, one in-flight batch, one synthetic authorization scope."""
    def __init__(self, idle_seconds):
        self.idle = idle_seconds
        self.queue = asyncio.Queue(maxsize=16)
        self.process = None
        self.batches = []

    async def embed(self, value):
        future = asyncio.get_running_loop().create_future()
        self.queue.put_nowait((value, future))
        return await future

    async def close(self):
        proc = self.process
        if proc is None:
            return
        proc.stdin.close()
        try:
            await asyncio.wait_for(proc.wait(), 5)
        except asyncio.TimeoutError:
            proc.kill()
            await proc.wait()
        self.process = None

    async def exchange(self, batch):
        if self.process is None:
            self.process = await asyncio.create_subprocess_exec(
                sys.executable, str(Path(__file__).resolve()), "--worker",
                stdin=asyncio.subprocess.PIPE, stdout=asyncio.subprocess.PIPE)
        proc = self.process
        proc.stdin.write((json.dumps([v for v, _ in batch]) + "\n").encode())
        await proc.stdin.drain()
        line = await proc.stdout.readline()
        if not line:
            raise ConnectionError("worker exited")
        vectors = json.loads(line)
        if len(vectors) != len(batch) or any(len(v) != 4 for v in vectors):
            raise ValueError("unexpected batch shape")
        self.batches.append(len(batch))
        for (_, future), vector in zip(batch, vectors):
            if not future.done():
                future.set_result(vector)

    async def serve(self):
        try:
            while True:
                try:
                    timeout = self.idle if self.process else None
                    first = await asyncio.wait_for(self.queue.get(), timeout)
                except asyncio.TimeoutError:
                    await self.close()
                    continue
                batch = [first]
                while len(batch) < 3 and not self.queue.empty():
                    batch.append(self.queue.get_nowait())
                batch = [item for item in batch if not item[1].cancelled()]
                if not batch:
                    continue
                try:
                    await asyncio.wait_for(self.exchange(batch), 30)
                except Exception as error:
                    await self.close()
                    for _, future in batch:
                        if not future.done():
                            future.set_exception(error)
        finally:
            await self.close()


async def check():
    manager = Manager(idle_seconds=0.5)
    supervisor = asyncio.create_task(manager.serve())
    try:
        assert manager.process is None
        values = [3, 1, 2, 0, 2]
        result = await asyncio.gather(*(manager.embed(i) for i in values))
        assert manager.batches == [3, 2]
        assert result == [[float(j == i) for j in range(4)] for i in values]
        first = manager.process
        assert await asyncio.wait_for(first.wait(), 10) == 0
        assert await manager.embed(3) == result[0]
        assert manager.process is not first
        # Force a lost worker. Only a fresh request may start a replacement.
        manager.process.kill()
        await manager.process.wait()
        try:
            await manager.embed(1)
        except ConnectionError:
            pass
        else:
            raise AssertionError("missing failure notification")
        assert await manager.embed(1) == result[1]
        assert "onnxruntime" not in sys.modules
        print("ONNX CPU fixture OK: lazy start, batches 3+2, idle exit, crash and restart")
    finally:
        supervisor.cancel()
        await asyncio.gather(supervisor, return_exceptions=True)
        await manager.close()


if __name__ == "__main__":
    if sys.argv[1:] == ["--worker"]:
        worker()
    elif __debug__:
        asyncio.run(check())
    else:
        raise SystemExit("Run without Python optimization flags")
